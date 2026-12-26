# Spec 3j201: shared setup for the Slack reconnect tests and the third-owner-send tests

## 0. Status

LOCKED.

Scope: `tests/slack/watch/reconnect.rs`, `tests/human_inbound/rate_limits.rs`. Tests only; no `src/`
change. Main checkout, branch `develop`, base `6d2cdfe`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Three reconnect tests serve two connections with the same script around one differing trigger; two
rate-limit tests build the same paired sender, send twice and send a third time. Ledger E165, E166,
E169, E170. Rejected: a helper that also asserts the refusal (hides the behaviour under test); a
setup-only helper for the rate tests (tried, the findings stayed). E167 and E168
(`tests/human_inbound/bot_reply.rs`) stay open: four trial shapes either left the finding or raised a
new one, so this spec does not touch them.

## 2. `tests/slack/watch/reconnect.rs`

`async fn reconnect_server<F, Fut>(recovery: Value, first_connection: F) -> WsFake`: a two-connection
`ws_fake`; each connection gets `hello`; the first then runs `first_connection(socket)` and ends; the
second sends `recovery`, reads one message and waits 50 ms. Used by
`watch_reconnects_after_a_disconnect_envelope_with_a_new_url`,
`watch_reconnects_on_oversized_frame` and `watch_reconnects_on_an_oversized_fragmented_message`. Each
keeps its trigger (including its sleep), its recovery envelope literals and its
`assert_delivers_after_one_reconnect` text.

## 3. `tests/human_inbound/rate_limits.rs`

`async fn third_owner_send(limits: Limits, scope: &str, sender_name: &str, third_body: &str) ->
Option<Response>`: `None` exactly when `RemoteFixture::start` returns `None`; otherwise sender in
`RemoteMode::Send`, pair, `first` and `second` accepted, the third send, shutdown, the response. The
session and gateway bindings live until the helper returns. Used by
`one_agent_outbound_window_refuses_its_third_message` and
`outbound_refusal_prefers_sender_when_both_windows_are_full`, each keeping its `Limits`, names, body
and its own `assert_refused`. The one ordering change: the fixture is shut down before the refusal is
asserted, not after.

## 4. Out of scope

Other tests (sibling reconnect tests differ in connection count, hello or config), `bot_reply.rs`,
`src/`, the fixtures' own modules, ledger, changelog.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test slack -- --list` and `--test human_inbound -- --list` unchanged.
- CodeScene compare: the findings for E165, E166, E169, E170 are gone and none is added.
- The tester checks every trigger, literal and assertion is unchanged, and runs these mutants, each
  isolated, one at a time, in `src/` of a scratch copy, bounded and watched as usual; none
  re-executes the a2amx binary. A kill counts only at the expected observation. The rate tests skip
  silently without `bwrap`; a skip counts as not run.
  - `src/slack/watch.rs:300`, a non-disabled `disconnect` returns `Closed`: the disconnect test
    loses the recovery event.
  - `src/slack/watch.rs:244`, a `tungstenite::Error::Capacity` read error returns `Closed`: both
    oversized tests lose the recovery event. (Shows recovery, not each size cap separately.)
  - `src/daemon/admission.rs:111`, the sender window dropped for outbound only (`&windows[1..]`):
    the one-agent test sees the third send accepted.
  - `src/daemon/admission.rs:98-109`, the sender and total window tuples swapped: the precedence
    test sees the total-window detail.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| the three reconnect tests share the two-connection script, differing in trigger and envelope | `reconnect.rs` | read (trial diff) |
| the shape clears the four findings and adds none | `cs check` in scratch | probed by developer |
| the trial passes `slack` (97) and `human_inbound` (55), fmt and clippy on those targets | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. Both helpers are tagged `engineering` by
the consultant. Final run by the architect: 2387 passed, 0 failed, 3 ignored; fmt and clippy clean;
CodeScene 162 to 158, no new finding. All mutants caught (tester: the four of section 5; architect:
the window check `>=` made `>`, which failed both rate tests).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| trial | developer | setup-only helpers did not clear the rate or bot-reply findings; a longer bot-reply helper raised Excess Number of Function Arguments | rate tests share the third send too; E167 and E168 left open |
| draft review | consultant | the mutants lacked expected observations, and the rate tests skip silently without `bwrap` | section 5 names each source line and observation; a skip counts as not run |
