# Spec 3j241: pin the Discord gateway's reconnect pacing

## 0. Status

LOCKED. Scope: `tests/discord/gateway_reconnect.rs`. Does not touch: `src/`, any other test file,
`docs/`, `CHANGELOG.md`, `AGENTS.md`. Main checkout, branch `develop`. Public seam:
`a2amx::discord::{Discord, DiscordConfig}` against the fake gateway (`common::fake_discord`).
Context `a2amx-gateway-pacing-3j241`.

## 1. Why

Three faults in the watch's pacing pass every test in `tests/discord`: the identify timestamp is
not updated, the wait for `identify_gap` is skipped, and `reconnect_base` is replaced by a fixed
300 ms. In the existing tests the reconnect backoff is longer than the identify gap, or only an
upper bound is asserted or the lower bound is too low to tell 1 s from 300 ms. The product code
is correct; only the tests are missing.

## 2. `tests/discord/gateway_reconnect.rs`: two new tests

Both use real time and start from `common::fake_discord::ws_config`, overriding only what is
named below, with `first_heartbeat_delay` set to 30 s (so no heartbeat races a close). The fake
sends HELLO on every connection before reading. Handlers are detached, so they only record; the
test task asserts the recorded ops and that the fatal event names 4004, with a 10 s timeout.

1. `gateway_waits_the_identify_gap_between_successive_identifies`: `reconnect_base` 1 ms,
   `identify_gap` 2 s, three connections. Each reads the first client frame and records its
   arrival time and `op`. Connections 0 and 1 then send `{"op":9,"d":false}`; connection 2 closes
   with 4004. Assert the ops are `[2, 2, 2]`, and each of the two gaps between arrivals is at
   least 800 ms. The margin below 2 s is deliberate: the client stamps after it sends, so a late
   read of one frame shortens the observed gap. The second gap is what fails when the timestamp
   is set only once or never.
2. `gateway_waits_the_configured_reconnect_base_before_resuming`: `reconnect_base` 1 s, two
   connections. Connection 0 reads the identify, sends
   `{"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}`, records the time and then closes
   (`Message::Close(None)`). Connection 1 records the arrival time of the first client frame and
   closes with 4004. Assert that frame's `op` is 6, and that it arrived at least 900 ms after the
   recorded time.

No existing test changes. A helper is allowed only where the two tests (or an existing one in
this file) would otherwise repeat the same frames and it reads better; none only to quiet a
tool.

## 3. Out of scope

`src/discord/watch.rs`, the Slack watch, the existing gateway tests and their bounds, and every
CodeScene finding that exists today.

## 4. Acceptance

1. `cargo test --test discord` passes; `cargo clippy --all-targets -- -D warnings` and
   `cargo fmt --check` pass.
2. Each new test passes 20 runs in a row.
3. `scripts/codescene-count.sh compare` of a scan of `HEAD` against a scan of the staged
   candidate shows no added row (the architect runs it).
4. Tester, scratch copy only, all mutants isolated (no re-exec path), in
   `src/discord/watch.rs`, each making at least one new test fail:
   a. remove `connection.last_identify = Some(Instant::now());` (test 1);
   b. set it only when `last_identify` is `None` (test 1);
   c. skip the `identify_gap` sleep (test 1);
   d. pass `Duration::from_millis(300)` instead of `config.reconnect_base` to
      `backoff_duration` (test 2).

## 5. Claims about current behavior

| Claim | Where | Verified |
| --- | --- | --- |
| Op 9 with `d: false` drops the session and reconnects through `identify_or_resume` | `src/discord/watch.rs`, `Outcome::Reidentify`; `gateway_resume_skips_identify_gap_and_preserves_identify_timestamp` | read |
| A close without a code after READY leads to a resume (op 6) | same test, `handshakes` ops `[2, 6, 2]` | read |
| The wait is `backoff_duration(reconnect_base, exponent, reconnect_max)`, first exponent 0 | `run_watch` | read |
| A resume does not wait for `identify_gap` | `identify_or_resume` returns before it | read |
| The three faults survived `tests/discord` when spec 3j238 ran them | spec 3j238 review record | probed then, not rerun |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (a2amx-consultant, model not stated);
developer Antigravity CLI, Gemini Helium (Medium), one model slot; tester OMP,
`opencode-go/deepseek-v4.1-flash`. BLOCKED/amend cycles: 0.

| Found in | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | Test 1 could fail on correct code: the client stamps after the send, so a late read shortens the observed gap | gap raised to 2 s with an 800 ms floor before lock |
| draft review | consultant | HELLO was not required on every connection and a heartbeat could race a close; §1 overstated what existing tests lacked | amended before lock |
| tester pass | tester | Only lower bounds are pinned: a fixed wait above the floor would pass | verification debt |

The tester's four mutants were killed, and both tests passed 20 repeats and a run with one busy
loop per core. Architect spot check in a scratch copy: stamping only the first identify, a fixed
300 ms reconnect wait and a quarter of the identify gap are caught; moving a stamp before the
wait survives and is equivalent, because the stamp after the send overwrites it. All changes are
`engineering`; CodeScene stays at 98 with nothing added. Consultant did not review the built
diff.
