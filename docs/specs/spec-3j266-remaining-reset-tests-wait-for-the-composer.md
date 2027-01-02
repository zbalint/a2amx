# Spec 3j266: the remaining reset tests wait for the fake composer

## 0. Status

LOCKED. Branch `develop`, main checkout. Context `a2amx-3j266-reset-race`.

**Scope:** `tests/broker/reset_basics.rs` and `tests/daemon/confine.rs`. No product code. Does not
touch the owner's `AGENTS.md` change.

## 1. Why

Spec 3j237 made the `daemon_cli` reset tests wait for the reset gate. Three tests in two other test
binaries still send `reset` right after creating a session whose fake composer has not yet written
`ESC[?2004h`. A loaded full run failed one of them with `not_ready: reset gate rejected step 1 of 1:
screen not ready`.

## 2. Change

- `tests/broker/reset_basics.rs`, `reset_runs_the_sequence_for_a_listed_controller` and
  `reset_holds_message_delivery_until_sequence_finishes`: after `spawn_reset_target`, call the
  existing `wait_claude_ready(dir.path(), &target)`.
- `tests/daemon/confine.rs`, `reset_through_a_session_token_keeps_the_confinement_of_the_target`:
  keep the session id from the `Response::Created` of the target and, before sending `Reset`, wait
  with `common::eventually` until an admin `Explain` of that id reports `ready == Some(true)`
  (`Explain` takes an id, not an address). The `Reset` request itself stays as it is.

No other wait, and no change to a fixture script, deadline or assertion.

## 3. Out of scope

Product code. `reset_denies_unlisted_and_unnamed_senders_without_touching_the_screen`: it is
rejected before the gate and passes with a delayed composer.

## 4. Acceptance

- Red before, green after: with `sleep 2; ` put temporarily before the `printf` of the fake
  composers in both files, `cargo test --test broker reset_` and `cargo test --test daemon
  reset_through_a_session_token` fail in the three tests above and nowhere else before the change,
  and pass after it. Remove the sleeps.
- The daemon test returns early without `bwrap`; run it where `bwrap` works and say so.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| With the delay, exactly those three tests fail | temporary edit, restored | probed |
| For these generic fixtures `ready` and the reset gate read the same condition (bracketed paste on, not scrolled) | `src/daemon/views.rs:248`, `src/session/reset.rs:151-178` | read by the consultant |
| `wait_claude_ready` polls `Explain` until `ready == Some(true)` | `tests/broker/main.rs:492-507` | read |
| The `reset_steps` tests already call it | `tests/broker/reset_steps.rs:37,66,98` | read |

## Amendment 1: one shared ready wait

Written inline, the daemon wait made its test a CodeScene `Large Method`. `wait_claude_ready` from
`tests/broker/main.rs` moves unchanged to `tests/common/ready.rs` as `wait_until_session_ready` (it is
already used for generic and agy sessions), its broker callers are renamed, and the daemon test calls
it. Scope adds `tests/common/ready.rs`, its `mod` line in `tests/common/mod.rs` and the `tests/broker` files that call it.

**Acceptance:** as §4; `cs check` reports nothing new in any touched file.

## Amendment 2: the fourth test

The tester found one more: `reset_rejects_an_in_flight_native_delivery_as_busy` in
`tests/broker/reset_in_flight.rs` sends one `Reset` without waiting for its OMP composer; with the
delayed fixture (`tests/broker/main.rs`, the `printf` of the OMP target) the gate answers
`not_ready` before the in-flight check answers `busy`. Call
`common::ready::wait_until_session_ready(dir.path(), &reset.target)` after `omp_reset_target`.
Scope adds that file. Red before, green after, with the same temporary delay.


## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); no developer (the architect made the
test-only change); tester OMP opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| found at | by | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | `Explain` takes an id, not an address; the daemon test needs `bwrap` | fixed before lock |
| implementation | architect | the inline wait made the daemon test a CodeScene `Large Method` | Amendment 1 (the existing broker wait, shared) |
| implementation | architect | putting it in `tests/common/mod.rs` added a `Low Cohesion` finding | its own module, `tests/common/ready.rs` |
| tester pass | tester | a fourth test, `reset_rejects_an_in_flight_native_delivery_as_busy`, had the same race; the consultant and the architect had cleared it by reading | Amendment 2 |

With a 2 s delay before the composer's ready signal, the four tests fail before the change and pass
after it. Design tag: engineering.
