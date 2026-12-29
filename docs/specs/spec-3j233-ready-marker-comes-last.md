# Spec 3j233: the graceful-exit tests wait for the reset gate, not only the marker

## 0. Status

LOCKED. Scope: the ready wait in `src/session/exit/tests.rs`
(`graceful_exit_holds_the_reset_guard_and_spaces_the_two_keys`) and in the fixture constructor of
`tests/daemon_cli/kill_and_down.rs`. The Python scripts do not change. No product code. Main
checkout, branch `develop`, context `a2amx-flake-repro-2026-12-29`.

## 1. Why

`graceful_exit_holds_the_reset_guard_and_spaces_the_two_keys` failed 6 of 30 runs with 16 busy
loops on 4 cores (0 of 20 unloaded), each time on `assert!(exited)`. The fixture runs under
`python3 -u`, so each `write` reaches the terminal on its own. It writes `fixture-ready` first and
the composer (rules and prompt) afterwards. The test waits only for the marker, so it can call
`graceful_exit` on a half-drawn screen, where the reset gate correctly refuses and the call
returns `false`. A 0.5 s sleep between the two writes makes it fail every time.

`tests/daemon_cli/kill_and_down.rs` has the same order. It has not been seen to fail.

Moving the marker after the composer would not be enough: a terminal read can end between the
marker and the cursor restore that follows it, and the gate reads the cursor position.

## 2. Change

The tests wait for the condition `graceful_exit` checks.

- Library test: after the fixture starts, poll until `session.reset_gate_preview()` is `None`,
  with the same 10 s deadline and 20 ms step. This replaces the marker wait.
- `kill_and_down.rs` fixture: in every mode whose screen is a ready composer (Claude and Agy),
  after the existing marker wait, wait with the existing `screen_contains_until` helper for
  `explain worker` to show `reset: gate open`, and assert it. The `not-ready` mode keeps the marker
  wait only.

The deadlines, scripts and assertions about behavior do not change.

## 3. Out of scope

The key-gap bound `0.25..0.8` (not seen to fail). `tests/daemon_cli/activity_notices.rs`. The
pairing test `pairing_true_confirmation_writes_record_with_ids`, a separate flake whose cause is
unknown. Product code.

## 4. Acceptance

- Red proof before the change, in the checkout and restored by checksum: with `time.sleep(0.5)`
  between the marker write and the composer write, the library test fails. The same sleep in the
  `kill_and_down.rs` script fails at least one of its tests; record which.
- After the change, the same two sleeps make no test fail.
- The library test passes 30 times in a row under 4 busy loops per core. Stop the loops by process
  id afterwards.
- `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass. The
  count of passed tests is unchanged.
- The full suite, the busy-loop run and the mutants are heavy runs: ask the architect for the slot
  before each and report when it is done.
- Mutants, in a scratch snapshot with every bound of AGENTS.md, both isolated from
  re-execution, in `src/session/exit.rs`: (a) remove the second `press_exit_key` for Claude and
  Agy, (b) ignore the result of `reset_gate_reason`. Name the tests that fail for each. Timeout
  paths take more than 10 s.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| The library fixture writes the marker before the composer, under `python3 -u` | `src/session/exit/tests.rs:283-315` | read |
| `graceful_exit` returns `false` without sending a key when the gate gives a reason | `src/session/exit.rs:69-85` | read |
| The delayed composer makes the library test fail | 0.5 s sleep, one run, file restored | probed |
| The `kill_and_down.rs` fixture has the same order and runs under `python3 -u` | `tests/daemon_cli/kill_and_down.rs:85-97,146` | read |
| `explain` shows `reset: gate open` from the same gate decision `graceful_exit` uses | `src/session/reset.rs:123-133`, `src/daemon/views.rs:192-205`, `src/table.rs:246-249` | read |
| The gate rejects while the cursor is off the composer's prompt row | `src/harness.rs:224-282,375-440` | read by the consultant |
