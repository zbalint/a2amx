# Spec 3j7: the Slack watch loop gets one owner for a connection's state, and the envelope filter is split by what it decides

## 0. Status

ACCEPTED (LOCKED at 7a924fa), amended after the consultant's pre-lock review (9 findings, see section 7). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at `c039e7b`. Context: `a2amx-codescene-refactor-3j7-2026-12-06`. Plan file for the developer: `/tmp/a2amx-3j7-developer-plan.md`.
Developer: junior (every function keeps its behaviour and has dense existing tests in `tests/slack/watch.rs`; the design is fixed below).

**Scope (may be edited):**
- `src/slack/watch.rs` (the whole change);
- tests: a new `tests/slack/watch_envelopes.rs` and its `mod` line in `tests/slack/main.rs`, only for pins this spec names; no existing test changes (a pin that proves a behaviour change is a BLOCKED, not an edit).

**Does not touch:** `src/slack.rs`, `src/chat_ws.rs`, `src/discord/`, `src/gateway.rs`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` (no user-visible change), `docs/` (no module moves a responsibility), `.semgrep/`, `scripts/`, every other test file.
Public test seams: `a2amx::slack::Slack` and its `watch()` against the fake websocket server in `tests/common`, exactly as `tests/slack/watch.rs` does. `mentions_only_others` is `pub(crate)` and stays as it is.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/slack/watch.rs` has nine: Overall Code Complexity (file), Bumpy Road at `run_pass` (`:143`), `frame_loop` (`:199`) and `handle_frame` (`:239`), Excess Number of Function Arguments (5) at `frame_loop` and `handle_frame`, Complex Method at `handle_frame` (cc 10) and `decode_envelope` (cc 13), and Complex Conditional at `parse_ts` (`:375`).

The numbers point at three real design problems:

- `frame_loop` and `handle_frame` both take the same three things (`sender`, `own_user_id`, `allowed_bots`) plus the socket: that is one connection's context passed by hand.
- `run_pass` writes the "a fatal Slack API code ends the watch, anything else is transient" decision twice (after `auth_test` and after `open_connection`).
- `decode_envelope` decides two different things in one 50-line chain: whether the envelope carries a plain top-level channel message at all, and whether that message is one the gateway should forward (valid ids, not its own, bot allowlist, text, mentions).

A senior developer would name those. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `frame_loop` is called only by `run_pass`; `handle_frame` only by `frame_loop`; `decode_envelope` only by `handle_frame`. | `src/slack/watch.rs:174,226,263` | read |
| `run_pass` maps `SlackError::Api(code)` with `is_fatal_api_code(&code)` to `Outcome::Fatal(format!("Slack rejected the token: {code}"))` and every other error to `Outcome::Transient`, after both `auth_test` and `open_connection`. | `:149-166` | read |
| `handle_frame` returns `None` to continue, `Some(Outcome)` to end the pass; a non-object or non-JSON text frame, ping, pong and binary frames continue. | `:239-279` | read |
| An envelope with an `envelope_id` is acknowledged even when `decode_envelope` returns `None`; the event is sent before the ack; a closed receiver ends the pass with `Closed` without an ack. | `:262-273` | read |
| `decode_envelope` checks, in order: envelope type `events_api`, event is an object, event type `message`, no `subtype`, `channel_type` absent or `channel`, `ts` present, `thread_ts` absent or equal to `ts`, `user` present, `valid_id(user)` and not the own id, a `bot_id` field requires an allowlist entry for `user`, `channel` present and valid, non-empty `text`, parsable `ts`, not mentions-only-others. | `:296-348` | read |
| Existing tests cover each filter, the nine fatal codes, backoff, ping and silence, oversize frames, hello timeout and backpressure. | `tests/slack/watch.rs` (1515 lines, 32 tests) | read (names) |

## 3. Target shape

All in `src/slack/watch.rs`; names are the contract, bodies may differ in detail.

1. `impl From<SlackError> for Outcome`: `Api(code)` with a fatal code gives `Fatal("Slack rejected the token: {code}")`, anything else `Transient`. `run_pass` uses it at both call sites (`.map_err(Outcome::from)?` or an equivalent match arm); `run_pass` is otherwise restructured only as far as this needs. The developer may instead pull out `async fn open_socket(slack, bot_user_id) -> Result<chat_ws::Socket, Outcome>` if that makes `run_pass` a straight line with `?` (it removes the unreachable `let Some(own_user_id) else`); either is accepted, the name `classify` is not locked.
2. `struct Connection<'a> { sender: &'a mpsc::Sender<Event>, own_user_id: &'a str, allowed_bots: &'a [AllowedBot], socket: chat_ws::Socket }` (the socket owned, as `connect_and_hello` returns it by value). Methods:
   - `async fn run(&mut self, ping_every: Duration) -> Outcome`: the former `frame_loop` body with ONE exit: each `select!` arm evaluates to an `Option<Outcome>` (stale timer: `Some(Transient)`; ping tick: a failed send gives `Some(Transient)`, else `None`; socket read: `Some(Ok(frame))` refreshes `last_activity` then `self.on_frame(frame).await`, `Some(Err(_)) | None` gives `Some(Transient)`), and one `if let Some(outcome) = step { return outcome; }` follows the `select!`. The arm futures name fields (`self.socket.next()`), never a `&mut self` method, so the borrows split;
   - `async fn on_frame(&mut self, frame: Message) -> Option<Outcome>`: `Text` goes to `on_text`, `Close` gives `Some(Transient)`, other frames `None`;
   - `async fn on_text(&mut self, text: &str) -> Option<Outcome>`: parse, object check, then `disconnect_outcome(&value)` for `disconnect`, then `forward_envelope`;
   - `async fn forward_envelope(&mut self, value: &Value, envelope_id: &str) -> Option<Outcome>`: decode, send the event, then the ack, exactly the former order and outcomes (including the `// shortcut: G19` comment kept verbatim on the send).
   `run_pass` builds the `Connection` after `connect_and_hello`, so `frame_loop` and `handle_frame` no longer exist and no function has more than 4 arguments.
3. `fn disconnect_outcome(value: &Value) -> Option<Outcome>` (free, pure; a single caller, kept because it names the protocol decision and keeps `on_text` flat): `type == "disconnect"` gives `Some(Fatal("Slack Socket Mode is disabled for this app"))` when `reason == "link_disabled"`, else `Some(Transient)`; any other value `None`.
4. `decode_envelope` is split by what each part decides:
   - `fn channel_message(value: &Value) -> Option<(&serde_json::Map<String, Value>, &str)>`: envelope type `events_api`, the event object, event type `message`, no `subtype`, `channel_type` absent or `channel`, `ts` present, `thread_ts` absent or equal to `ts`; returns the event and its `ts` (the shape checks only, so `ts` is read once);
   - `decode_envelope` keeps the content checks (ts, user, own id, bot allowlist, channel, text, `parse_ts`, mentions) and builds the `Event`. Order of the checks that can observably differ is preserved (none can: each returns `None`), but the own-user comment stays on its check.
5. `parse_ts` keeps its checks and returns `None` for the same inputs; the repeated "non-empty ASCII digits" test becomes one local closure or a `fn all_digits(text: &str) -> bool`, used for both halves. No behaviour change for any input (`secs` keeps its 11-digit cap, `micros` exactly 6 digits).
6. `run_watch`, `Watch`, `Outcome`, `valid_socket_url`, `mentions_only_others`, `unescape`, `is_fatal_api_code`, `connect_and_hello`, `set_fatal` are unchanged.

## 4. Behaviour preservation (pins)

The consultant showed that three pins first drafted here already exist: the disconnect reason (`watch_reconnects_after_a_disconnect_envelope_with_a_new_url`, `tests/slack/watch.rs:411`), send before ack (`watch_applies_backpressure_when_the_queue_is_full_and_loses_nothing`, `:644`, asserting only `E1` is acked at `:691`) and ack of an envelope that decodes to nothing (`watch_acknowledges_envelopes_of_other_types_and_ignores_them`, `:339`, and the bad-ts rows of `:134`). They are not repeated.

Two rules are unpinned today and one of them is on the delivery path. Add both to `tests/slack/watch_envelopes.rs` before the change and show them green:

- `events_api_envelope_without_envelope_id_is_not_forwarded`: a message envelope with no `envelope_id`; a following normal envelope arrives, the first never does, and exactly one ack (the second's) is sent (mutant: decode before reading the id).
- `non_object_json_frame_keeps_the_connection`: with `ws_fake(1, ..)` the fake sends `[1]`, then a valid message envelope; the event arrives from the same connection (a connection counter stays at 1) (mutant: `on_text` returns `Some(Transient)` on a non-object).

The new file must score cs 10.00 with no `warn:` line (3j6 lesson); a poll helper or an envelope builder is shared with `message_envelope` only if it can be reused without editing `watch.rs`, else a local one.

Mutants named equivalent or unobservable, recorded in the review record and not pinned: `all_digits` accepting an empty half (equivalent: `"".parse::<u64>()` fails and the micros half is held to 6 digits), `Message::Close(_)` returning `None` (equivalent: the stream ends and the next read gives `Transient`), removing `is_object` (equivalent: `.get` on an array is `None`), `Outcome::Closed` replaced by `Transient` on a dropped receiver (unobservable: `Watch::drop` aborts the task first). A `> 12` or `>= 11` change to the secs length cap survives (no test uses an 11- or 12-digit secs value): a gap off the delivery path, recorded in `docs/verification-debt.md`.

The tester runs the mutation pass on each early return of `channel_message` and `decode_envelope`, the `From<SlackError>` fatal branch at both sites, the ack-after-send order, and the single exit of `run` (stale, ping failure, read error each ending the pass).

## 5. Order of work, and acceptance

1. Add the two pins, run `cargo test --test slack`, show them green.
2. Make the change; no existing test edited.
3. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, all clean.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/slack/watch.rs tests/slack/watch_envelopes.rs`: no `warn:` line for either file. If one remains, the developer reports the cs line and the reason; the architect judges (no contortion).
5. `git status --short` shows only the assigned files.

## 6. Out of scope

`tests/slack/watch.rs` (itself has cs findings; a later spec), `src/slack.rs`, behaviour changes of any kind, a shared envelope module with Discord.

## 7. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not exposed to the architect); developer (junior) openai-codex/gpt-5.6-luna, advisor not exposed; tester (omp) opencode-go/deepseek-v4.1-flash, advisor not exposed. BLOCKED/amend cycles: 0 (one pre-lock amendment).

Pre-lock consultant findings, all accepted:

Consultant findings, all accepted: (1) three drafted pins already exist, dropped; (2) equivalent and unobservable mutants named; (3) `run` must evaluate each arm to an `Option<Outcome>` with one exit, else Bumpy Road stays; (4) `envelope_id` gap and non-object frame pinned, `Close` mutant equivalent; (5) test count 32 not 36; (6) `From<SlackError>` or `open_socket` instead of the name `classify`; (7) `disconnect_outcome` kept; (8) `channel_message` returns `ts`; (9) file complexity judged after the change.

After lock:

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | Three drafted pins already existed; `run` would keep its Bumpy Road; test count 32 not 36; `ts` read twice | Spec amended before lock |
| Tester pass | tester | Five required-field checks on the delivery path (envelope type, `payload.event`, `ts`, `user`, `channel`) survived: the draft, the consultant and the developer all counted filters by name, not each `?` as a mutant | One test with five single-fault envelopes (fix request 1); architect re-ran two of the five mutants, both killed |
| Tester pass | tester | The connection counter of the non-object pin could not fail (`ws_fake(1)`) | `ws_fake(2)` with a second-connection flag |
| Tester pass | tester | `Connection::run` clean end of stream has no seam; seconds cap boundary unpinned | Two rows in `docs/verification-debt.md` |
| Developer | developer | A 20 ms sleep made the ack check flaky | Replaced by a `Notify` barrier |
| Architect review | architect | One missing blank line before a function, one before the `impl` | Fixed by the architect |
| Process | tester | The tester removed the developer's scratch directory while the developer ran its mutants | The developer re-ran them in a fresh directory; recorded, no code effect |

Equivalent: `Message::Close` arm, ping send failure, read `Err` as `None`, micros all-digits, empty half, event `as_object`. Unobservable: `Closed` on a dropped receiver. Tag: `engineering` for every change (the three-argument context, the repeated fatal-code decision and the two-job envelope filter are real design points).

Result: eight of the nine findings are cleared (`src/slack/watch.rs` 7.89 to 9.38; the new test file scores 10.00). Left open, not a false positive: `Overall Code Complexity` on `src/slack/watch.rs`, the file-level mean cyclomatic complexity (remaining contributors: `decode_envelope`, `mentions_only_others`, `unescape`, `valid_socket_url`, `connect_and_hello`, `run`). Splitting them further only to lower a mean would be a cs-driven change; it stays on the list for a later look.
