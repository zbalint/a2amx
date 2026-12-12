# Spec 3j58: `Relay::event` becomes a bot handler and a human handler

## 0. Status

LOCKED. Context id `a2amx-relay-event-3j58-2026-12-12`. Base: `develop` at the commit that holds this spec. Branch: `develop` (no new
branch). Scope (edit): `src/relay.rs` (the `event` method and two new methods next to it); new pins in a new test module
`tests/relay/inbound_failures.rs` plus its one `mod` line in `tests/relay/main.rs`; `docs/verification-debt.md` only if a surviving
mutant is classed no seam. No other `src/` file, no `docs/` except the module table row if a responsibility moves (none does), no
`AGENTS.md`, no `Cargo.toml`. Behavior-preserving except the one ordering change in section 3. Not a public-interface change.

## 1. Why

CodeScene flags `src/relay.rs:239` (`Relay::event`): Complex Method (cc 11) and Bumpy Road Ahead (2 bumps); the whole-tree count of
789 at `a59d180` lists both. The method handles two different kinds of inbound chat event in one body: a bot's event (tagged
notices through a rate limiter, posted with `send_tagged`) and a human's event (the paired author only, posted with `send`). Each
kind has the same three outcomes (the daemon answers with a line, answers with nothing, or the request fails and the relay is marked
broken) and the same fallback (while the daemon is unreachable, say so), and the "unreachable" reply is written twice for each
kind, once for the already-broken case and once for the failed-request case. A reader cannot see that the two cases are one rule.

The shape a senior would write without the finding: one handler per kind, each trying the daemon when the connection is up and
falling through to the single unreachable reply when it is down or just failed. This is an `engineering` change. If the split leaves
one of the two findings, the review record says why and the spec does not chase it.

Rejected: a parameter object or a trait for "bot or human" (two methods with different post calls and different authors; an
abstraction over two cases adds a layer); a `notify_unreachable` helper with one caller per kind (the fall-through already gives
one call site per kind); moving the broken/paused state into the `Gateway` type (it lives in `Relay` for the reconnect timing).

## 2. Target shape

All in `src/relay.rs`, inside `impl<P: ChatProvider> Relay<P>`.

- `async fn event(&mut self, event: Event)`: `if self.paused { return; }`, then
  `if event.bot.is_some() { self.bot_event(event).await } else { self.human_event(event).await }`. Nothing else.
- `async fn bot_event(&mut self, event: Event)`: `if !self.broken`, match `self.gateway.inbound_bot(&mut self.daemon, event.clone())`
  with two arms: `Ok(reply)` posts `reply` with `post_tagged` when it is `Some` and then `return`s (the one arm that returns);
  `Err(error)` calls `mark_broken()` and `tracing::warn!(%error, "daemon bot inbound request failed")` and falls out of the `if`.
  After the `if`, behind a one-line comment saying the daemon is down or just failed, the one unreachable reply:
  `if let Some(tagged) = self.gateway.bot_notice(&event, UNREACHABLE_LINE, Instant::now()) { self.post_tagged(&event.channel, &tagged).await }`.
- `async fn human_event(&mut self, event: Event)`: the same shape over `self.gateway.inbound(&mut self.daemon, event.clone())`: the `Ok(reply)`
  arm posts a `Some` line with `post_line` and returns; the `Err(error)` arm calls `mark_broken()` and
  `tracing::warn!(%error, "daemon inbound request failed")` and falls out of the `if`. After the `if`, the one unreachable reply:
  `if event.author == self.paired_author { self.post_line(&event.channel, UNREACHABLE_LINE).await }`. On this fall-through the author
  check is the only guard for the broken path (it is not defense-in-depth there; on the `Err` path alone `Gateway::inbound` has already
  returned `Ok(None)` for a stranger before any daemon call, so a stranger never reaches it). The comment is reworded to say that.
- `post_line`, `post_tagged`, `mark_broken`, `reconnect_if_due`, the loop in `serve` and every `Gateway` method are unchanged.
  `event.clone()` stays where it is today (the `Event` is needed again after the call).

## 3. Order of effects

Unchanged: a paused relay ignores every event before anything else; a broken relay never calls the daemon; a human event from
anyone but the paired author never gets a reply (no `UNREACHABLE_LINE` either); a bot notice is rate-limited by `bot_notice`, and a
notice for the control channel is `None`. The one change: on a failed daemon request the `warn` log line is now written before the
unreachable reply is posted (today it is written after). The two go to different sinks (stderr and the chat provider), no test
can order them deterministically, and a failed post is logged by `post_line` itself; the spec accepts this and the review record
names it. A rejected event leaves nothing behind.

## 4. Claims about existing code

| Claim | Basis |
| --- | --- |
| `event` is cc 11 with 2 bumps; its only caller is the `watch.recv()` arm in `serve` | read, `src/relay.rs:239`, `target/scratch/base-3j58/findings.tsv`; grep over `src` |
| the human `Err` path posts `UNREACHABLE_LINE` only to the paired author, after `mark_broken` and before the warn; the bot `Err` path posts the `bot_notice` result (a `Tagged`) the same way (match at 253-270, `Err` arm 260-269) | read, `src/relay.rs:253-290` |
| `bot_notice` returns `None` for the control channel and when its limiter says no (10 min window, `src/gateway.rs:16,198`); `inbound` returns `Ok(None)` for a bot event or any author but the paired one before any daemon call; `inbound_bot` returns `Ok(None)` for the control channel before any daemon call and `Ok(Some("not linked"))` for an unbound channel without one; a repeated message id returns `Ok(None)` before the limiter (`record_id`) | read (consultant), `src/gateway.rs:130-137,168-182,189-200,275-282` |
| existing tests pin: the broken state for a bot event (one tagged notice, a human reply untagged) and for strangers (`daemon_down_answers_only_the_paired_author_and_reconnects_after_restart`), the human event dropped while paused, over-limit bot refusal, and a relay broken while the daemon is healthy (initial sync fails, a paired human gets `UNREACHABLE_LINE`) | read, `tests/relay/provider_seam.rs:565`, `tests/relay/outbound_and_reconnect.rs:207`, `tests/relay/sync_and_members.rs:219-225`, `tests/relay/provider_seam.rs:631`, `tests/relay/startup_failures.rs:39` |
| no test pins a bot event while paused, nor either `Err` path with the relay not yet broken (the daemon-down tests let a tick mark the relay broken first, or race it); no test pins `broken` for a bot event with a healthy daemon (the stub cannot fail `ensure_category`) | grep over `tests/relay` for `paused`, `inbound_bot` and `UNREACHABLE_LINE` (consultant and architect) |
| a tokio `interval`'s first tick fires at once, so a long `sync`/`idle` setting only delays the second tick; the fixtures return when the first channel appears, before `serve`'s first ticks have necessarily run | read (consultant), `src/relay.rs:171-172`, `tests/common/mod.rs:388`, `tests/relay/provider_seam.rs:268` |
| `StubProvider::member_count` always returns `Ok(2)` and `connect_control` refuses a start over the limit, so only `FakeDiscord` (`set_member_count`) can pause a relay; `SeamFixture` hardcodes its `gateway.toml`, `BotReplyFixture::start_with_config` takes the whole toml | read (consultant), `tests/relay/provider_seam.rs:93-95,237`, `src/relay.rs:118-125`, `tests/relay/bot_reply.rs:32`, `tests/relay/sync_and_members.rs:95-150` |
| `mark_broken` in the `Err` paths only speeds up what the next `sync_tick`/`idle_tick` does anyway (a failed `sync` or `pump` marks it broken; later events on the dead `Client` get `Err` and the same reply), so dropping it is observable only by timing | read, `src/relay.rs:192-216`, `src/client.rs:146-151` |

## 5. Pins (written first, shown passing on the unchanged code)

New module `tests/relay/inbound_failures.rs`; each test states its subject in its name; no fixture setup is copied. Pins 2 and 3 reuse
`BotReplyFixture::start_with_config` (it takes the whole `gateway.toml`, so `sync` and `idle` can be `"1h"`; `parse_duration` accepts it,
`src/config.rs:114-147` bounds are 1 ms to 3650 d). The event itself must be the first thing to notice the dead daemon, but a long
interval only delays the second tick: the first `sync` and `idle` ticks fire at once and run when `serve` starts. So after the fixture is
ready each of pins 2 and 3 waits a bounded settle (at least 300 ms, with a comment naming the first-tick race) before it shuts the
daemon down, so that both first ticks have run against the healthy daemon. The tester reports the kill rate of each `Err`-path mutant
over several runs, because a residual race can still let a tick win.

1. `a_bot_event_while_paused_is_ignored`: a bot event while the member check has paused the relay posts nothing. Only `FakeDiscord` can
   pause a relay (`set_member_count`); the developer tries a bot-authored message on it. If the fake cannot produce an event with
   `bot` set, the developer reports it (a question, no copying, no edit of `provider_seam.rs`), the pin is dropped and the architect
   records a no-seam row.
2. `a_failed_daemon_request_answers_the_paired_human_once`: daemon shut down after the settle, one paired-author event on a bound agent
   channel: exactly one `UNREACHABLE_LINE` through `send`.
3. `a_failed_daemon_request_posts_one_tagged_notice_to_a_bot`: same state, a bot event on the bound agent channel (not the control
   channel, not an unbound one: both return before the daemon is called): exactly one `UNREACHABLE_LINE` through `send_tagged` to that
   bot, and a second bot event with a distinct, higher message id on the same channel inside the limiter window posts nothing more
   (the same id would be dropped by the dedup before the limiter and pass for the wrong reason).

A stranger event gets no pin of its own: `Gateway::inbound` returns `Ok(None)` for it before any daemon call, so it never reaches the
`Err` path, and the broken path is already pinned by `daemon_down_answers_only_the_paired_author_and_reconnects_after_restart`. The
existing broken-state pins stay unchanged.

## 6. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only `src/relay.rs`, `tests/relay/inbound_failures.rs`, `tests/relay/main.rs`, this spec and, if the
   tester finds a no-seam survivor, `docs/verification-debt.md`.
3. CodeScene compare against `target/scratch/base-3j58` (a scan of the base commit): `src/relay.rs` findings never rise; total at
   most 789; no added key (the new test file adds none). Expected: the two `src/relay.rs:239` findings gone; if one remains the review
   record says why. Scan form: `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out DIR --index` after `git add` of the
   changed files, then `compare target/scratch/base-3j58 DIR`; the developer runs `git restore --staged .` afterwards and the architect
   repeats the scan.
4. Pins 1 to 3 pass on the unchanged code before `src/relay.rs` is edited (contract tests; a pin dropped under pin 1's rule is reported).
5. Mutation pass (tester, scratch snapshot, bounded, narrow-then-full; none touches `exe`, `current_exe` or `foreground`; all
   isolated): the `paused` check removed; `bot_event` and `human_event` swapped in the dispatch; the `Err` path of either handler
   returning without the unreachable reply; the author check removed from the human reply; the `Ok(Some)` post dropped in either
   handler; `broken` not honored (the daemon called while broken; expected: killed for `human_event` by `startup_failures.rs:39`, and a
   survivor for `bot_event` classed no seam, since the stub cannot fail `ensure_category`, so a row in `docs/verification-debt.md`
   and, being a message-delivery path, the owner's approval to stay open); `mark_broken` dropped in an `Err` path (expected: unobservable,
   see claims; classify honestly); `send_tagged` used for the human reply and `send` for the bot reply. Each survivor is classed
   equivalent, unobservable, no seam or gap.
6. The a2amx binary of a working session is not rebuilt from this tree.

## 7. Out of scope

`serve`, `sync_tick`, `idle_tick`, `reconnect_if_due`, `pump`, `Gateway` and its limiter, the note texts and `UNREACHABLE_LINE`, the
existing relay tests and their findings, `src/relay_files.rs`.

## Amendment 1 (developer QUESTION m_12808, verified by the architect)

Read: `FakeDiscord` only emits Discord `MESSAGE_CREATE` payloads and `src/discord/watch.rs:622` sets `bot: None`, so it cannot produce a
bot event; `BotReplyFixture`, `start_with_config` and its fields are private to `mod bot_reply` (`tests/relay/bot_reply.rs:9-60`), so a
sibling module cannot use them. Section 5's fallback (drop pin 1 as a no-seam row) would leave the paused-bot-event path, a
message-delivery path, open for the owner to approve, when a small test-side seam closes it. Decision:

1. Scope adds `tests/relay/bot_reply.rs` (visibility only: `pub(super)` on `BotReplyFixture`, `start_with_config` and the fields or
   accessors the new pins need; no behavior change) and `tests/relay/provider_seam.rs` (one change: `StubProvider::member_count`
   reads a shared settable count, default 2 so every existing test is unchanged, with a `pub(super)` setter; the `Arc` is cloned
   with the provider like `calls`). The section 5 ban on editing `provider_seam.rs` is lifted for exactly this.
2. Pin 1 becomes: `BotReplyFixture::start_with_config` with a short `member_check`, set the stub count over the relay's limit
   (`src/relay.rs:404-412`), wait until the relay has paused (the observable is that an inbound paired-human event gets no reply, or
   a stub call count that stops growing; the developer names the one used), send a bot event on the bound agent channel (a Slack
   stub event with `bot` set, as the existing bot pins do) and assert nothing is posted. Pin 1 passes on the unchanged code.
3. Acceptance item 2's file list adds the two files above. Everything else in the spec stands.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning and working, no advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness. BLOCKED/amend cycles: 1 (Amendment 1, raised as a QUESTION). Change tag: `engineering` (one handler per kind, the unreachable reply written once per kind); CodeScene 789 to 787, both `src/relay.rs:239` findings gone, no added key.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the pins assumed a long `sync`/`idle` keeps the ticks away; a tokio interval's first tick fires at once, so a tick could mark the relay broken before the event | pins 2 and 3 settle 300 ms before the daemon is shut down; tester ran each Err-path mutant 5 times, 5/5 killed |
| draft review | consultant | pin 3 (stranger) could not reach the Err path: `Gateway::inbound` returns `Ok(None)` before any daemon call | pin dropped, reason stated in section 5 |
| draft review | consultant | the claims table missed `startup_failures.rs:39`, the only test that kills "broken not honored" in `human_event` | added to the claims and the mutation plan |
| draft review | consultant | pin 1 and pins 2 and 3 named no fixture; the stub cannot pause, `SeamFixture` hardcodes its toml | fixtures named in section 5 (later amended, below) |
| draft review | consultant | pin 4's limiter oracle would pass for the wrong reason with a repeated message id | distinct, higher id required |
| draft review | consultant | the target shape's `Ok(None) => return` beside `Ok(Some) => post; return` hid which arm falls through | one `Ok` arm, a visibly falling-through `Err` arm; the "defense-in-depth" comment reworded |
| implementation | developer | `FakeDiscord` cannot emit a bot event and `BotReplyFixture` is private to its module; the spec's fallback would have left the paused-bot path open | Amendment 1: visibility-only edits in `bot_reply.rs`, a settable stub member count in `provider_seam.rs`; pin 1 kept. A miss of the architect's draft: both facts were readable and not read |
| architect review | architect | the first diff added a CodeScene Large Method (pin 3, 90 lines) in the new test file | event builders and wait helpers added; tests back to 735 |
| architect review | architect | `_tx` renamed to `tx` after it became used by the pins | done |
| tester pass | tester | survivor `bot_broken_guard`: calling `inbound_bot` while broken is not observable, the stub cannot fail `ensure_category` | no seam; row in `docs/verification-debt.md`; the human side is killed by `startup_failures.rs:39` Disposition: the lock text of section 5 said a message-delivery no-seam survivor needs the owner's approval to stay open; that over-states `AGENTS.md`, where only a gap on a security or message-delivery path does. This one is class no seam (a ledger row with what would close it), so no approval is required and none was sought; the section 5 wording is superseded by this note. |
| tester pass | tester | survivors `bot_mark_broken` and `human_mark_broken` | unobservable (the next tick or event gives the same replies; only reconnect timing differs), as the spec's claims table predicted |
| tester pass | tester | one unrelated first-run failure `attach_session::client_file_prefix_reaches_attached_session`, passing on rerun | recorded as a flake |

Architect's own mutants (both killed, `src/relay.rs` restored by checksum): the `return` removed from the human `Ok` arm (killed by `sync_and_members::unlisted_agent_channel_is_unbound`) and from the bot `Ok` arm (killed by `provider_seam::over_limit_bot_burst_posts_one_tagged_refusal_line`). Checks on the final tree: `cargo test` 2080 passed, 0 failed, 3 ignored; clippy, fmt and `git diff --check` clean. Accepted ordering change: on a failed request the warn line is logged before the reply is posted. Tester notes of untested edges (control-channel bot event while broken, unbound bot channel while broken, a stranger not calling the daemon) are not in this spec.
