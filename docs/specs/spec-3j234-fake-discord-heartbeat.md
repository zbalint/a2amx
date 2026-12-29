# Spec 3j234: the fake Discord guild asks for a realistic heartbeat interval

## 0. Status

LOCKED. Scope: one value in `tests/common/fake_discord/guild.rs` (`handshake`), with a comment.
No product code. Main checkout, branch `develop`, context `a2amx-flake-repro-2026-12-29`.

## 1. Why

`pairing_true_confirmation_writes_record_with_ids` failed 4 of 30 runs under load on the 10 s
`eventually` timeout. The fake guild's `HELLO` asks for `heartbeat_interval: 50` ms. A starved
client does not see the acknowledgement in time, closes with "heartbeat not acknowledged" and
resumes. Frames the fake had already written to the old connection are not read, and the fake
does not replay anything on resume, so the message the test pushed (the pairing code) is gone and
the relay waits for it.

A successful resume against real Discord replays the missed events, and the client resumes from a
sequence that does not pass an unread frame, so the loss seen here comes from the fake. This is not
a claim that the client can never lose an event: Discord may reject a resume, which starts a fresh
session.

## 2. Change

`heartbeat_interval` becomes `45_000`, with a comment: the fake does not replay on resume, so it
must not provoke a reconnect by itself. Nothing else changes.

## 3. Out of scope

Replay on resume in the fake. `tests/common/fake_discord/ws.rs` and the heartbeat tests in
`tests/discord/`, which choose their own intervals. The Slack fakes. Product code.

## 4. Acceptance

- Red before, green after, on the built `relay` test binary pinned to one CPU
  (`taskset -c 0`) together with four busy loops pinned to the same CPU: the named test run up to
  200 times. Before the change it fails with `condition becomes true: Elapsed` (no other failure
  counts; if all 200 pass, report that it did not reproduce); after it, 200 of 200 pass. Stop the
  loops by process id.
- No test depends on the fake guild reconnecting by itself: `cargo test` passes with the same
  count, and `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| The fake guild asks for a 50 ms heartbeat | `tests/common/fake_discord/guild.rs:345` | read |
| The failing run shows both frames written to the socket, then "heartbeat not acknowledged", then a second connection, then the timeout | temporary logging, one failure at run 18, files restored | probed |
| The resume sequence follows hand-off to the channel and ignored dispatches, never an unread frame | `src/discord/watch.rs:108-118,480-514`, `tests/discord/gateway_session.rs:276-286` | read |
| A long first heartbeat adds no startup or shutdown wait | `src/discord/watch.rs:72-77,200-209,401-411` | read by the consultant |
| The heartbeat tests in `tests/discord/` use their own fake socket, not the fake guild | grep of `tests/` for `FakeDiscord` | read |

## Review record

Models: architect and implementer Claude Sonnet 5.6; consultant codex (model not stated); tester
omp, openai-codex/gpt-6.1-terra (advisor model not exposed); no developer (one-value change made
by the architect). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | The draft implied the client cannot lose events against real Discord; a resume can be rejected | Claim narrowed in §1 |
| draft review | consultant | The draft's red check counted any failure and did not say what a non-reproduction means | Acceptance names the one failure and the report if all runs pass |
| tester pass | tester | `tests/discord/gateway_session.rs` has a similar, unreproduced risk (100 ms heartbeat, no replay) | Recorded in backlog I35 as suspected; out of scope |

Checks: before the change the named test failed pinned to one loaded core (architect run 18 with
temporary logging, tester run 4 of the old value in a scratch copy); after it, 200 of 200 passed
for each of them. Architect: fmt, clippy and `cargo test` (2420 passed, 0 failed, 3 ignored). The
only mutant is the old value, killed under load and timing-dependent.
