# Spec 3j243: remove three timing hazards from the tests

## 0. Status

LOCKED. Scope: `tests/discord/gateway_session.rs`, `tests/discord/gateway_reconnect.rs`,
`tests/discord/gateway_queue.rs`, `tests/discord/gateway_backlog.rs`, `tests/attach_cli/viewer.rs`, `tests/agy_plugin.rs`. Does not
touch: `src/`, any other test or fixture, `docs/`, `CHANGELOG.md`, `AGENTS.md`. Main checkout,
branch `develop`. Context `a2amx-flaky-margins-3j243`.

## 1. Why

- The fake gateway announces a 100 ms heartbeat interval in tests that are not about heartbeats
  and does not acknowledge them. A stall of a few hundred milliseconds then makes the client
  close the connection and reconnect. With a 300 ms stall added before READY,
  `gateway_resume_skips_identify_gap_and_preserves_identify_timestamp` fails with ops
  `[2, 2, 2]` instead of `[2, 6, 2]`.
- `viewer::interactive_focus_report_forwards_without_resetting_idle_clock` failed once under a
  parallel full run with "deadline has elapsed". It waits 2 s for the viewer switch that is due
  within about 0.5 s, a margin of about 1.5 s.
- A test in `tests/agy_plugin.rs` leaves an orphan `sleep 60`: the probe timeout kills the shell
  and not its child.

## 2. Gateway tests: a heartbeat interval that cannot expire

Change `hello(&mut socket, 100)` (in `serve_replayed_connection`: `hello(socket, 100)`) to
`45_000` at these call sites, and nothing else:

| File | Tests or helpers |
| --- | --- |
| `gateway_session.rs` | `gateway_resume_uses_session_and_last_delivered_sequence`, `gateway_resume_skips_identify_gap_and_preserves_identify_timestamp`, `gateway_4007_and_4009_clear_session_and_grow_identify_gaps`, `resume_after_dispatch`, `gateway_invalid_session_identifies_after_gap_and_fatal_is_persistent` |
| `gateway_reconnect.rs` | `gateway_reconnect_backoff_is_capped`, `gateway_silent_hello_times_out_and_reconnects`, `gateway_op7_reconnects_with_resume`, `gateway_rejects_untrusted_resume_url_and_reports_fatal_once`, `gateway_fatal_close_codes_are_persistent_errors` |
| `gateway_queue.rs` | `serve_replayed_connection`, `malformed_gateway_frames_do_not_stop_later_events` |

Other intervals are unchanged. The first heartbeat still fires at a random time within the
interval; an early one is harmless because the next check is 45 s later. No listed test depends
on heartbeats; if one fails with the new interval, report BLOCKED with the evidence.

Two more tests use a 1000 ms interval, do not acknowledge the first heartbeat, and wait on the
test task while connected, so a stall can close them too. Each sets
`first_heartbeat_delay = Some(Duration::from_secs(30))` on its config, and nothing else changes:
`gateway_session.rs::gateway_resume_seq_tracks_last_handoff_before_reconnect` and
`gateway_backlog.rs::backlog_drains_in_arrival_order`.

## 3. `tests/attach_cli/viewer.rs`: the focus test

In `interactive_focus_report_forwards_without_resetting_idle_clock`:

- `--viewer-after` becomes `6`.
- Record `typed = Instant::now()` just before sending `x`.
- The wait before the focus report ends at `typed + 4 s` (today: 2.5 s after `x` was seen).
- The wait for `ClientFrame::Mode { viewer: true }` ends at `typed + 9 s`
  (`tokio::time::timeout_at`), and after it the test asserts `typed.elapsed()` is under 9 s,
  because the wait also accepts a frame that arrived earlier and can win on a late poll.
- The switch is expected 6 to 7 s after `typed` (the client checks once a second); a focus report
  that reset the idle clock would switch no earlier than 10 s. `typed` is a `std` `Instant`;
  convert it for the `tokio` deadlines (`tokio::time::sleep_until` or the existing `eventually`).

Nothing else in the file changes.

## 4. `tests/agy_plugin.rs`

In `failing_probe_leaves_no_agy_state_and_probe_timeout_is_capped_at_five_seconds`, the fake
binary's `sleep 60` becomes `exec sleep 60`.

## 5. Out of scope

Product code, the fake gateway helpers, other tests' timeouts, the other flaky rows in the
backlog.

## 6. Acceptance

1. `cargo test --test discord --test attach_cli --test agy_plugin`,
   `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
2. Temporary 300 ms stall before the READY send in connection 0 of
   `gateway_resume_skips_identify_gap_and_preserves_identify_timestamp`: the test passes
   (on the old code it fails: probed). Reverted and checked by checksum.
3. Tester, in a scratch copy: a client change in `src/attach/model.rs` that lets a focus report
   reset the idle clock makes the focus test fail at the viewer wait, after the focus report was
   forwarded. The mutant starts the binary under a PTY, so the repo's mutant bounds apply.
4. The test in §4 leaves no process of its own behind: the pid the fake records (or, for this
   fake, a `sleep 60` whose start time is after the run began) is gone after running it alone.
5. Architect: `scripts/codescene-count.sh scan --out <base> HEAD`, `scan --out <cand> --index`,
   `compare <base> <cand>` adds no row.
6. The full `cargo test` passes before the push (the Sonar pre-push step runs it).

## 7. Claims about current behavior

| Claim | Where | Verified |
| --- | --- | --- |
| An unacknowledged heartbeat closes the connection at the next timer | `src/discord/watch.rs`, `on_heartbeat_timer` | read |
| The first heartbeat fires at a random fraction of the interval unless `first_heartbeat_delay` is set | `Heartbeat::start` | read |
| The stall fails the resume test | forced run | probed |
| A focus report sent 3.1 s after `x` still passed the focus test once; this does not exclude an ordering race | forced run | probed |
| The focus failure seen on 2026-12-30 was the 2 s wait | only "deadline elapsed" was recorded | not verified |
| `sh` does not replace itself for the last command here | backlog I37, tester observation | not rerun |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (a2amx-consultant, model not stated);
developer Antigravity CLI, Gemini Helium (Medium), one model slot; tester OMP,
`opencode-go/deepseek-v4.1-flash`. BLOCKED/amend cycles: 0.

| Found in | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | Two tests with a 1000 ms interval also wait on the test task without acknowledging, one through a server heartbeat request | added to §2 before lock |
| draft review | consultant | The viewer wait accepts an earlier frame and can win on a late poll; one forced run did not exclude an ordering race; a global `pgrep` was weak evidence; the CodeScene and full-suite commands were incomplete | amended before lock |

With a 300 ms stall before READY the old resume test fails (`[2, 2, 2]`) and the new one passes.
A client that lets a focus report reset the idle clock fails the focus test (tester, rerun by the
architect). The focus test passed 20 of 20 under load. CodeScene stays at 98 with nothing added.
The change is `engineering`. Consultant did not review the built diff.
