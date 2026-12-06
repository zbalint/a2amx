# Spec 3j6: the Discord gateway connection loop becomes a small state machine with named steps

## 0. Status

ACCEPTED (LOCKED at 659f6f3), amended after the consultant's pre-lock review (10 findings, all accepted; see the review record at the end). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at `d07e673`. Context: `a2amx-codescene-refactor-3j6-2026-12-06`.
Developer: senior (a `select!` loop over a socket with ordering rules; risk is in the details, not the size).

**Scope (may be edited):**
- `src/discord/watch.rs` (the whole change: `connection_loop` and the types it uses);
- tests: new `tests/discord/gateway_backlog.rs` and its `mod` line in `tests/discord/main.rs`; no existing test changes unless a pin below proves a behaviour change (that is a BLOCKED, not an edit);
- docs: none (no module moves a responsibility; `docs/architecture.md` row `discord` already says "the gateway websocket connection and its reconnect rules").

**Does not touch:** `src/discord.rs`, `src/chat_ws.rs`, `src/slack/`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` (no user-visible change), `docs/backlog.md` (the architect updates F94), `.semgrep/`, `scripts/`, every other test file.
Public test seams: `a2amx::discord::{Discord, DiscordConfig}` against `ws_fake` (`tests/common/fake_discord.rs`), exactly as the existing `tests/discord/gateway_*.rs` do. No private function is tested directly.

## 1. Why

Owner goal (standing): zero CodeScene findings, then `cs` becomes a mandatory gate. `connection_loop` (`src/discord/watch.rs:271`, 131 lines) is the worst function left in `src`: Complex Method cc=27, Large Method, Bumpy Road (2 bumps), and 5 arguments. It has been open since spec 3fm moved it unchanged.

It is hard to read for a real reason, not only by the numbers: one `select!` body owns four jobs at once, the heartbeat timer with its acknowledgement flag, the backlog of events the consumer has not taken yet, the decoding of each frame into actions, and the bookkeeping of which sequence number a later Resume may claim. The rule "when nothing is waiting, the Resume sequence follows the last sequence read" is written out three times (READY, a filtered message, an ignored dispatch), and "the consumer took the event, so Resume may claim its sequence" twice. A reader cannot see the rule because it is spelled in five places.

A senior developer would give the backlog and the sequence rule one owner and let the loop select between three named steps. That is the target shape below. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `connection_loop` is called only by `run_connection`, with `(config, sender, connection, &mut socket, interval)`. | `src/discord/watch.rs:230-269` | read |
| The loop has three `select!` arms: backlog drain (`sender.reserve()`, guarded by a non-empty backlog), heartbeat timer, socket read. | `:271-410` | read |
| `Resume` reads `session.resume_seq`, never `last_seq`; `last_seq` is what a heartbeat reports. | `identify_or_resume` `:230-269` (the op 6 branch at `:238-248`), `heartbeat_payload(connection.last_seq)` | read |
| The three "nothing waiting" assignments are identical: `if waiting.is_empty() && let Some(session) = connection.session.as_mut() { session.resume_seq = connection.last_seq; }`. | `:330-334`, `:338-342`, `:369-373` | read |
| A message event with an empty backlog is `try_send`; `Full` queues it, `Closed` returns `Transient`; with a non-empty backlog it queues, or when `waiting.len() >= config.queue.max(1)` sends close code 4000 reason `event queue full`, clears the backlog and returns `Resume`. | `:333-351` | read |
| A missed acknowledgement at the next timer tick sends close code 4000 reason `heartbeat not acknowledged` and returns `Resume`; otherwise the timer sends a heartbeat with `last_seq`, clears the flag and re-arms for one interval. A server heartbeat request (op 1) sends one the same way and clears the flag but does not re-arm. | `:300-310`, `:367-372` | read |
| Existing pins: Resume sequence after filtered, other and handed-off dispatches (`gateway_resume_seq_tracks_*`), op 7 and op 9 `d:false` (`gateway_op7_*`, `gateway_invalid_session_*`), the unacknowledged-heartbeat close 4000 (`gateway_zombie_close_uses_code_4000`, `gateway_reconnects_with_resume_after_unacknowledged_heartbeat`), op 1 answered while the consumer is slow (`gateway_queue_reads_heartbeats_while_consumer_is_slow`). | `tests/discord/gateway_*.rs` | read |
| Overflow is pinned except its frame: `gateway_queue_reads_heartbeats_while_consumer_is_slow` (queue 2) reaches the overflow at the sixth sequence, asserts the Resume `seq` 3 and the replay of 4 to 6, so the mutants `>=` to `>` and `Overflow` returning `Queued` are already killed. The close code 4000 and the reason `event queue full` are asserted nowhere. | `tests/discord/gateway_queue.rs:19-150` | read |
| Not pinned today: the 4000 close and its reason on overflow; the guard `backlog.is_empty()` on a filtered message and on an `Other` dispatch (both existing `gateway_resume_seq_tracks_*` tests run with an empty backlog, so deleting the guard at either site survives, and Resume would then claim a sequence past events the consumer never took); op 9 with `d:true` (only `d:false` appears); `TrySendError::Closed` (unobservable at the seam: `Watch::drop` aborts the task). | grep of `tests/discord/` for `queue`, `4000`, `"op":9`; `gateway_session.rs:228-330` | probed and read |
| `config.queue.max(1)` in the backlog limit check is equivalent: the check runs only in the non-empty branch, where `len >= 1` always holds, so `len >= 0` gives the same result. The `max(1)` at `Watch::start` (channel capacity; `mpsc::channel(0)` panics) is a different, necessary one. | `:26`, `:346-357` | read |
| The READY guard `backlog.is_empty()` is equivalent: the backlog is created fresh per connection and READY is the first dispatch. | `:330-334` | read |

Not verified (the developer reads before the pins are written): the `ws_fake` helper's way to hold a consumer slow (use the `gateway_queue.rs` pattern with a `Notify`).

## 3. Target shape

All in `src/discord/watch.rs`; the types are private to it.

**`ConnectionState` gains two methods** (state that already lives there; the sequence rule gets one definition):
- `fn hand_off(&mut self, sequence: u64)`: Resume may now claim `sequence` (the consumer took the event). Sets `session.resume_seq = Some(sequence)` when a session exists.
- `fn follow_last_seq(&mut self)`: Resume may claim the last sequence read. Sets `session.resume_seq = self.last_seq` when a session exists. The caller applies it only when the backlog is empty (the rule is the caller's, the write is here).

**`Backlog`** (new): events read from the socket that the consumer has not taken, each with its sequence, and the limit.
- `Backlog::new(limit: usize) -> Backlog` (the caller passes `config.queue.max(1)`).
- `fn is_empty(&self) -> bool`.
- `fn offer(&mut self, sender: &mpsc::Sender<Event>, sequence: u64, event: Event) -> Offer`, where `enum Offer { Delivered, Queued, Overflow, ConsumerGone }`: with an empty backlog, `try_send` (Ok: `Delivered`; Full: queue it, `Queued`; Closed: `ConsumerGone`); with a non-empty backlog, `Overflow` (after clearing the backlog) when it holds `limit` entries, else queue it and `Queued`.
- `fn pop(&mut self) -> Option<(u64, Event)>`.

**`Heartbeat`** (new): the timer and the acknowledgement flag only; it never touches the socket.
- `Heartbeat::start(interval: Duration) -> Heartbeat`: the first tick after `interval * jitter` (today's `SystemTime` subsecond jitter, unchanged), `acknowledged = true`.
- `async fn elapsed(&mut self)`: awaits `&mut self.timer` and nothing else (no re-arm inside it, so it stays cancel-safe in `select!`).
- `fn acknowledged(&self) -> bool`, `fn acknowledge(&mut self)` (op 11), `fn sent(&mut self, rearm: bool)`: clears the flag; `rearm` true re-arms the timer for one interval (the timer arm), false leaves it (the op 1 answer).

**`Link<'a, S>`** (new): what travels together through one connection: `config: &'a DiscordConfig`, `sender: &'a mpsc::Sender<Event>`, `connection: &'a mut ConnectionState`, `socket: &'a mut WebSocketStream<S>`, `heartbeat: Heartbeat`, `backlog: Backlog`. The five loose arguments of `connection_loop` become one construction. It owns every socket write:
- `async fn run(mut self) -> Outcome`: the `select!` and nothing else. The futures name fields directly (`self.sender.reserve()`, `self.heartbeat.elapsed()`, `self.socket.next()`, the guard `if !self.backlog.is_empty()`); a `&mut self` method call inside a `select!` future would borrow all of `self` and not compile. Each handler calls one method below. A `reserve()` error maps to `Outcome::Transient` in the arm, as today.
- `fn forward(&mut self, permit: Permit<'_, Event>)`: the drain arm: pops the oldest, sends it, `connection.hand_off(sequence)`.
- `async fn on_heartbeat_timer(&mut self) -> ControlFlow<Outcome>`: not acknowledged: `close_for_resume("heartbeat not acknowledged")`; else `send_heartbeat()`, then `heartbeat.sent(true)`.
- `async fn on_message(&mut self, message: Option<Result<Message, tokio_tungstenite::tungstenite::Error>>) -> ControlFlow<Outcome>`: close frame to `classify_close`, error or end to `Transient`, other frame types ignored, text to `on_text`.
- `async fn on_text(&mut self, text: &str) -> ControlFlow<Outcome>`: a parse failure continues; `decode_op`; one `match` on `OpAction`: `Dispatch` to `on_dispatch`; `Heartbeat` to `send_heartbeat()` then `heartbeat.sent(false)`; `Reconnect | InvalidSession(true)` to `Break(Resume)`; `InvalidSession(false)` to `Break(Reidentify)`; `Ack` to `heartbeat.acknowledge()`; `Ignore | Hello` nothing.
- `async fn on_dispatch(&mut self, sequence: Option<u64>, action: DispatchAction) -> ControlFlow<Outcome>`: sets `connection.last_seq` when the frame has a sequence; `Ready` creates the session when it has an id; `Message(Some(event))` goes to `deliver` and returns its result; every other path falls through to ONE `if self.backlog.is_empty() { self.connection.follow_last_seq() }` after the match (so the guard is written once, not three times). A `Ready` without a session id still reaches that line, as today.
- `async fn deliver(&mut self, sequence: u64, event: Event) -> ControlFlow<Outcome>`: calls `Backlog::offer`: `Delivered` calls `hand_off`, `Queued` nothing, `Overflow` calls `close_for_resume("event queue full")` and breaks with `Resume`, `ConsumerGone` breaks with `Transient`.
- `async fn send_heartbeat(&mut self) -> Result<(), Outcome>`: one send of `heartbeat_payload(last_seq)`, a send failure is `Err(Outcome::Transient)`. The only place the heartbeat is built.
- `async fn close_for_resume(&mut self, reason: &'static str) -> Outcome`: sends the close frame with code 4000 and the reason (a send failure is ignored, as today) and returns `Outcome::Resume`. The only place a 4000 close is built.

`run_connection` builds the `Link` and calls `run`. `connection_loop` ceases to exist. `Backlog::offer` clears the backlog on `Overflow` before the close is sent; today the close is sent first and the clear follows. Nothing observes the difference (the connection ends either way) and this is the one permitted reordering.

Expectation (the architect's review checks it): cohesive methods named in the domain's terms, no method with more than three parameters besides `self`, no state bag or flag threaded through helpers, no out-parameter accumulator, no duplicated `if backlog empty and session` block.

## 4. Behaviour preservation

The change is a pure refactor. Order of effects inside each frame is unchanged: `last_seq` is set before the dispatch is acted on; a send failure on a heartbeat answers `Transient`; the close frame of an overflow is sent before returning `Resume`; the backlog is cleared on overflow; `acknowledged` becomes `false` after an op 1 answer. The `select!` keeps its three arms and its guard (`if !backlog.is_empty()`), so which arm runs when several are ready stays tokio's choice, as today.

Pins to write FIRST (they go in `tests/discord/gateway_backlog.rs`), all through `Discord::watch` against `ws_fake`, each passing on the current code before the refactor:
1. `queue_overflow_closes_with_code_4000_and_reason_event_queue_full`: the scenario of `gateway_queue.rs` (queue 2, a stalled consumer, overflow at the sixth sequence), reading the close frame with `next_raw_frame` (`tests/common/fake_discord.rs`); asserts code 4000 and reason `event queue full`. Nothing else about overflow is re-asserted.
2. `ignored_dispatch_behind_a_waiting_event_does_not_advance_resume`: queue 1; READY `s:1` with a session id; MESSAGE `s:2` (into the channel); MESSAGE `s:3` (the backlog); a `CHANNEL_CREATE` `s:4`; the fake then closes the socket. The Resume frame's `seq` must be 2, never 4. A second test of the same name stem with a filtered message (a `guild_id` other than the configured one) instead of `CHANNEL_CREATE`.
3. `invalid_session_resumable_resumes_the_same_session`: READY `s:1` with `session_id` `S`, then op 9 with `d:true`; the next connection's first client frame is op 6 with `session_id` `S` (not op 2). Without a READY first, Resume and Identify both send op 2 and the mutant survives.

There is no pin for the backlog `max(1)` (equivalent) or `TrySendError::Closed` (unobservable); both are recorded as such in the review record.

## 5. Order of work, and acceptance

1. The developer writes pins 1 to 3, runs them on the unchanged code (`cargo test --test discord`) and reports them passing. The developer's own mutation check is a sanity check only; the independent pass is the tester's (step 4). Against the CURRENT code: pin 1 fails if the close code at the `event queue full` send changes from 4000 or its reason changes; pin 2 fails if `waiting.is_empty() &&` is deleted at the `Other` or at the filtered-message site (the two writes at `:338` and `:369`; not the READY site, which is equivalent); pin 3 fails if `if resumable { return Outcome::Resume; }` is removed.
2. Refactor per section 3. No existing test changes.
3. Acceptance, run fresh on the final tree: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; `git status --short` lists only `src/discord/watch.rs`, `tests/discord/main.rs` and `tests/discord/gateway_backlog.rs` (the spec is committed at lock); `CS_DISABLE_VERSION_CHECK=1 cs check src/discord/watch.rs` shows no `warn:` line for any function in the file, and the file score does not fall below 8.83; the file stays under 1,000 lines. The developer runs `cs check` after the refactor and before the report. If `on_dispatch` or `on_text` still trips Complex Method, move the `OpAction` arms or the `Ready` handling into a named method; do not add a parameter object or split by line count.
4. Tester pass with mutation, in a scratch copy: the heartbeat close, the ack clear on op 1, `follow_last_seq` at its single call site (deleting the guard), `hand_off` after drain and after `Delivered`, the overflow comparison (`>=` to `>`), the `Reconnect | InvalidSession(true)` arm, the 4000 code and both reasons. The READY-path guard is equivalent; the tester does not ask for a kill there.

## 6. Out of scope

`run_watch` and its backoff table (separate finding, not in this function); `identify_or_resume`; `decode_op`; changing any wire behaviour, timeout or close code; Slack's `src/slack/watch.rs` (similar shape, its own spec); the status of `TrySendError::Closed`.

## 7. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not exposed to the architect); developer (senior, agy) planning and working Gemini 4 Hydrogen (Medium), no advisor; tester (omp) planning and working opencode-go/deepseek-v4.1-flash, advisor attached but not exposed. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | Claimed the overflow was unpinned; its Resume sequence is pinned by `gateway_queue_reads_heartbeats_while_consumer_is_slow` (queue 2, seq 3) | Row corrected; pin 1 narrowed to the 4000 close code and reason |
| Draft review | consultant | Pin 2 (queue 0) targeted an equivalent mutant: the limit check runs only with a non-empty backlog | Pin dropped, mutant recorded as equivalent |
| Draft review | consultant | No pin for the empty-backlog guard on filtered and `Other` dispatches (message-delivery path) | New pin 2 |
| Draft review | consultant | Pin 3 needed a READY session first, or Resume and Identify look the same | Pin 3 reworded |
| Draft review | consultant | `Heartbeat` and `Backlog` duplicated the 4000 close and the heartbeat send; the guard was written three times | `Link` owns every socket write; guard written once in `on_dispatch` |
| Draft review | consultant | Stale line numbers, mutants named against new code, untracked spec in acceptance, unstated signatures | Spec amended before lock |
| Tester pass | tester | Heartbeat close reason, the op 1 answer clearing the ack flag and the drain order of the backlog were unpinned (the drain order is a message-delivery gap) | Three pins added (fix request 1) |
| Tester pass | tester | Jitter of the first heartbeat (no seam), `Err`/end arm treated as `Continue` (suite hangs, no failing assertion; arm unchanged), `last_seq` kept on a dispatch without `s` | Three rows in `docs/verification-debt.md` |
| Architect review | architect | A non-JSON text frame ending the connection (parse-failure arm to `Break(Transient)`) survived all 40 tests; missed by the draft, the consultant and the tester | Pin added (fix request 2) |
| Architect review | architect | The new test file added 4 cs warnings (poll loop repeated 6 times, the dispatch JSON repeated, a 94-line fake); the spec required cs-clean only for `watch.rs` | Helpers and named fakes (fix request 3); file scores 10.00 |
| Architect review | architect | Mutant "READY session created with no `resume_seq`" survives: equivalent, `follow_last_seq` overwrites it | Recorded as equivalent; the redundant initialization was left, behaviour preserved |

Tag: `engineering` for the whole change (the shape follows from the duplicated sequence rule and the four jobs in one `select!` body). The cs score of `src/discord/watch.rs` went from 8.83 to 10.00, with no `warn:` line left in the file.
