# Spec 3j238: the Agy timeout test reaches the hanging command; wider reconnect bounds

## 0. Status

LOCKED, reviewed by the consultant before lock. Scope: `tests/agy_plugin.rs::agy_timeout_kills_a_hanging_subcommand` and
`tests/discord/gateway_session.rs::gateway_resume_skips_identify_gap_and_preserves_identify_timestamp`.
Tests only, plus the Agy timeout row of `docs/verification-debt.md`. Main checkout, branch `develop`, context `a2amx-flake-repro-2026-12-29`.

## 1. Why

- The Agy test passes 100 ms as the timeout. `install_with_timeout` first runs the installed
  binary's support probe under the same timeout; if that probe takes over 100 ms, the test gets a
  "timed out" error and passes without running the hanging stub. Its `elapsed < 2 s` bound is also
  tight: kill and output drain can take over 1 s.
- The gateway test uses `reconnect_base` 300 ms and `identify_gap` 700 ms with bounds of 550 and
  680 ms. A correct third handshake follows the second by the 600 ms backoff, so 80 ms of load
  fails it.

## 2. Changes

Agy test: timeout 2 s. The stub script writes its own PID to a marker file in the stub's
directory and then runs `exec sleep 60`, so the shell and the sleep are one process. Assert the
marker exists, the error contains `timed out`, `elapsed < 30 s`, and that the marker's process is
gone when the call returns (no `/proc/<pid>`). The elapsed bound and the error text alone do not
show a kill: without `child.kill()` the call still returns "timed out" after about 3 s. If the
process is alive, the test kills it before failing. The verification-debt row for this test is
removed, and the row on elapsed bounds is left as it is.

Gateway test: `reconnect_base` 1 s, `identify_gap` 2.6 s; `resume_gap < 2.4 s`;
`identify_after_resume >= 2 s` and `< 2.4 s`; the outer `watch.recv` timeout 10 s. A correct
client gives gaps of about 1 s and 2 s. A client that makes the resume wait for the identify gap,
or restarts the identify timestamp on resume, gives about 2.6 s and still fails. The test claims to
catch only these two faults.

## 3. Out of scope

Product code, production timeouts, other tests.

## 4. Acceptance

- Agy: with a temporary 300 ms sleep in the fake support binary of `Stub::layout`, the old test
  passes although the hanging stub never ran (show it with the marker), and the new test passes
  with the stub run. Removing `child.kill()` in the product must fail the new test (tester, in a
  scratch copy, and the leftover `sleep` is cleaned up).
- Gateway: each of the two client faults in §2, applied temporarily to `src/discord/watch.rs`,
  fails the new test; unchanged product passes. Temporary edits are restored by checksum.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| The support probe gets `timeout.min(5 s)` before any call to the agy program | `src/agy.rs:46-90,187-192` | read |
| Reconnect waits are `base * 2^exponent`, no jitter | `src/chat_ws.rs:29-33`, `src/discord/watch.rs:136-172` | read |
| The identify gap is measured from the last identify | `src/discord/watch.rs:274-292` | read |
| With a 300 ms support probe the old Agy test passes and the hanging stub never runs | temporary edit of the test, restored | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (a2amx-consultant, model not stated);
developer Antigravity CLI, Gemini Helium (Medium), for planning, working and advisor; tester OMP,
`opencode-go/deepseek-v4.1-flash` for planning and working, advisor model not exposed.
BLOCKED/amend cycles: 0.

| Found in | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | The Agy test could pass with the child still alive: the timeout error and the elapsed time do not show a kill | §2 asserts the stub's process is gone |
| tester pass | tester | Dropping the identify timestamp update, or ignoring `reconnect_base`, survives the gateway test and all of `tests/discord` | outside the two faults the spec claims; verification debt |
| tester pass | tester | A sibling Agy test leaves an orphan `sleep 60` (older than this change) | backlog I37 |
| tester pass | tester | Both tests can still fail wrongly on a long enough stall (2 s support probe, 400 ms of slack on the gateway bound) | accepted; noted in backlog I35 |
| architect review | architect | Skipping the identify-gap wait altogether survives all of `tests/discord`; the spec, the consultant and the tester did not find it | verification debt |

Architect spot check in a scratch copy: removing `child.kill()`, restarting the identify timestamp on
resume, removing the reconnect wait and tripling `reconnect_base` each fail the new tests; skipping
the identify-gap wait survives. All changes are `engineering`; none is `cs-driven`.

