# Spec 3j236: two timing assumptions in the drag-mode attach and reconnect-gap tests

## 0. Status

LOCKED. Scope: `attach_does_not_capture_session_already_in_drag_mode` in
`tests/attach_cli/scroll_and_mouse.rs` and `gateway_4007_and_4009_clear_session_and_grow_identify_gaps`
in `tests/discord/gateway_session.rs`. No product code. Main checkout, branch `develop`, context
`a2amx-flake-repro-2026-12-29`.

## 1. Why

- The attach test attaches right after `new`. The child may not have written `ESC[?1002h` yet, so
  the client sees a session without mouse mode, captures the mouse, and the test fails.
- The reconnect test asserts that the second identify gap is longer than the first by more than
  5 ms. The expected backoffs are 20 and 40 ms, so a first reconnect delayed by about 15 ms fails it.

## 2. Change

- Attach test: after `new` and before `attach`, poll `a2amx screen s1` until its output contains
  a line equal to `ready` (trimmed), with the file's `WAIT` as the polling deadline; every poll
  must exit 0. The child writes `ready` after the mode, so the daemon has then processed both.
- Reconnect test: `reconnect_base` becomes 100 ms, and the comparison of the two gaps is replaced
  by two lower bounds, `>= 100 ms` and `>= 200 ms`. A backoff that does not grow gives a second gap
  of about 100 ms. The floors cannot guarantee growth: a third connection delayed by 100 ms would
  hide a constant backoff. That is accepted; a delay never fails the correct code.

## 3. Out of scope

Product code. Deadlines. The upper bounds in the test above the reconnect test (550 and 680 ms),
which are also load-sensitive and stay listed in backlog I35.

## 4. Acceptance

- Attach test: red with a temporary `sleep 2; ` at the start of the child's script before the
  change, green with it after the change.
- Reconnect test: red with a temporary 40 ms sleep before `hello` on the second connection before
  the change, green with it after. In a controlled run, a temporary constant backoff (exponent
  forced to 0) is observed to fail the changed test. Remove every temporary edit.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| The attach test does not wait for the child before attaching; a delayed mode write fails it | `tests/attach_cli/scroll_and_mouse.rs:163-186` | probed |
| The reconnect test fails with a delayed second handshake | `tests/discord/gateway_session.rs` | probed |
| Backoff is `base * 2^exponent`, capped, without jitter | `src/chat_ws.rs:30-34` | read |
| `run_cli` returns the screen text of a CLI run | `tests/attach_cli/main.rs:34-39` | read |

## Review record

Models: architect and implementer Claude Sonnet 5.6; consultant codex (model not stated); tester
omp, openai-codex/gpt-6.1-terra (planning and advisor models not exposed); no developer (test-only
change made by the architect). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | A constant backoff with a slow third connection passes the 20/40 ms floors | Base raised to 100 ms, floors 100/200 ms; the limit is stated in §2 |
| draft review | consultant | A substring match for `ready` could match other text, and a failed `screen` call was not checked | Trimmed line equal to `ready`, exit 0 required |
| tester pass | tester | A constant backoff with delayed second and third Hello (150 and 120 ms) passes the new test and failed the old one | Accepted as §2 states: it needs a mutant and two delays at once; a delay never fails correct code |

Checks: before the change the attach test failed with a delayed child and the reconnect test with a
delayed second Hello; after it both pass; a constant backoff fails the new test. Architect: fmt,
clippy, `cargo test` (2420 passed, 0 failed, 3 ignored). Change tag: engineering.
