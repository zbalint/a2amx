# Spec 3j4: a session replies to an allowlisted Slack bot with `send_message(to="bot:<name>")`

## 0. Status

LOCKED. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, after spec 3j3 is committed (both edit `send_to_human` in `src/daemon/admission.rs`). Context: `a2amx-slack-bots`.
Developer: senior (a new recipient kind across the daemon queue, the wire, the gateway and the Slack post).

**Scope (may be edited):**
- `src/daemon/admission.rs` (`send_message` routing, `send_to_human` generalised to a human or bot recipient, `human_outbound_next`), `src/wire.rs` (`HumanOutboundMessage` gains `to`), `src/messaging.rs` (a helper that parses `bot:<name>`; reuse `valid_bot_name` and `BOT_SESSION_PREFIX`; the `Origin::Bot` envelope sentence, section 3.9);
- `src/gateway.rs` (`Gateway` holds the allowlist `name -> user_id`, `render_outbound` produces a tagged `Outbound` for a bot recipient, a failed `report_done` for an unknown bot), `src/relay.rs` (post a tagged outbound with `post_tagged`; it builds the `Gateway` at line 51, where `loaded.config.allowed_bots` is in hand, so the builder call goes there; `src/commands/gateway.rs` needs no change);
- tests: new `tests/human_inbound/bot_reply.rs` (registered in `tests/human_inbound/main.rs`), new `tests/gateway_bot_reply.rs`, a new file under `tests/relay/` for the tagged post through the stub provider (`tests/relay/provider_seam.rs` is 732 lines already), `tests/messaging/limits_and_envelopes.rs` (the exact bot envelope at line 266), and every test file with a `HumanOutboundMessage { .. }` literal that stops compiling: known `tests/human_inbound/outbound.rs:88`, `tests/wire/messaging.rs:216`, `tests/presence/owner_presence.rs:87` (the developer greps `HumanOutboundMessage {` in `tests/` and lists any other); `Gateway::new` keeps its signature (a builder method, as `with_notice_interval` does);
- docs: `docs/remote-messaging.md`, `docs/architecture.md` (module rows `gateway`, `daemon`), `docs/using-with-agents.md` (one sentence), `docs/backlog.md` (architect).

**Does not touch:** `src/slack*`, `src/discord*`, `src/config*`, `src/mcp.rs` (the `to` argument description is generic; section 3.9 explains why it stays), `src/daemon/trust.rs`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `.semgrep/`, `scripts/`.
Public test seams: `a2amx::client::Client` against a real daemon with an agent token and a gateway token (`tests/human_inbound`), `a2amx::gateway::Gateway` and `Next` (`tests/gateway*.rs`), the `ChatProvider` stub in `tests/relay/provider_seam.rs`.

## 1. Why

Live test, 2026-12-05 (owner, Slack): the owner's assistant bot (Majel) wrote to a session through the allowlist (spec 3j2), the session received it as `bot:majel`, and could not answer: `send_message(to="bot:majel")` fails `unknown_recipient`. The bot only sees the Slack channel, so a reply is a channel post that tags the bot.

**Owner decisions** (2026-12-05, chat): a message to `bot:<name>` goes out as a tagged message in the channel, "the same as my messages work": it goes to the sending agent's own channel, the one `human:owner` messages already use, and it needs the sender to be remote-enabled like a message to the owner. The owner-present warning (spec 3j3) is about messages to the owner and does not apply to a bot reply (section 3.1).

**Reasoning for the shape:** the daemon queue and the gateway outbound loop already carry exactly this: a stored message to the human side, fetched by `HumanOutboundNext`, resolved to the sender's channel by `Gateway::channel_for(from)`, and acknowledged with `HumanOutboundDone`. A bot reply reuses all of it and adds only the recipient's name on the wire and a tag at the post. The daemon cannot know the Slack user ID (the allowlist lives in `gateway.toml`, read by the gateway), so name resolution happens in the gateway.

Alternatives rejected: a separate outbound queue for bots (a second poll loop for the same rule); the daemon reading `gateway.toml` (the daemon would then depend on a provider file and the gateway's sandbox boundary); letting the agent pass a Slack user ID (an agent should address a configured name, never an arbitrary user).

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `send_message` handles `to == HUMAN_SESSION` through `send_to_human`, else resolves a session with `routable_recipient`, which returns `unknown_recipient` for an unknown name. | `src/daemon/admission.rs:130-170` | read |
| `send_to_human` stores the message with `recipient_session = HUMAN_SESSION` and `recipient_address = HUMAN_SESSION`, applying the sender window and the `human:out` window. | `src/daemon/admission.rs:53-100` | read |
| `human_outbound_next` returns `HumanOutboundMessage { id, from, subject, body }` for the oldest pending message addressed to `HUMAN_SESSION`, after re-checking that the sender is still eligible. | `src/daemon/admission.rs:318-355` | read |
| `Gateway::outbound` maps `message.from` to a channel with `channel_for`, returns `Next::Send(render_outbound(..))`, or `NeedChannel`, or reports done with `sent = false` when the sender is unknown. | `src/gateway.rs:168-205` | read |
| `render_outbound` builds the text from subject and body and splits it for the chat limit. | `src/gateway.rs:314-328` | read |
| `Relay::post_tagged(channel, &Tagged)` posts through `ChatProvider::send_tagged(channel, user_id, text)`; Slack implements it, Discord returns "not supported". | `src/relay.rs:279-290`, `src/slack.rs:421`, `src/discord.rs:365` | read |
| `valid_bot_name` and `BOT_SESSION_PREFIX` exist; agent names cannot contain `:`. | `src/messaging.rs:13,365` | read |
| `AllowedBot { name, user_id }` lives in the gateway config and reaches the Slack watch through `SlackConfig`. | `src/config/gateway_file.rs:50`, `src/commands/gateway.rs:138` | read |

Not yet verified (read at implementation): whether the store, the message views (`ListMessages`, `message_status`) or the envelope rendering assume that every message with `recipient_session == HUMAN_SESSION` is addressed to the owner; the developer lists every reader of `recipient_address`.

## 3. Behaviour

1. `send_message(to="bot:<name>")` where `<name>` satisfies `valid_bot_name` takes the `send_to_human` path with the same checks and the same rate windows, with two differences. It needs the sender's remote mode to be `Both` (a session that can also receive from bots), not `Send`: a send-only session is refused `not_permitted` ("remote messaging to a bot needs a session that can receive remote messages"), because a bot acts with the owner's authority and a prompt-injected send-only agent must not gain it as a tool; every session that received a bot message was `Both` already, so the live case is unaffected. And the 3j3 owner-present warning is not attached (the owner's terminal is not the recipient). An invalid bot name fails `unknown_recipient` as today.
2. The stored message keeps `recipient_session = HUMAN_SESSION` (so the one queue and its per-recipient cap stay) and sets `recipient_address = bot:<name>`.
3. `HumanOutboundMessage` gains `to: String` (`#[serde(default = ..)]` giving `human:owner` for an older daemon). `human_outbound_next` fills it from `recipient_address`.
4. The gateway holds `allowed_bots: HashMap<name, user_id>` set by a builder method. `Outbound` gains `tag: Option<String>` (today `{id, channel, pieces}`, `src/gateway.rs:33-38`; no test builds an `Outbound` literal). `render_outbound` for `to = bot:<name>` returns an `Outbound` with `tag: Some(user_id)`; for `human:owner` it is unchanged, `tag: None`. A bot name missing from the allowlist makes `Gateway::outbound` call `report_done(.., false)` and drop the message, like an unknown sender: the sender sees `failed` in `message_status`.
5. The relay posts each piece of a tagged `Outbound` with `post_tagged` (every piece, so a split reply still addresses the bot), otherwise with `send`. A post error reports `sent = false` as for a human message.
6. Discord: `parse_allowed_bots` rejects `allowed_bots` unless the provider is Slack (`src/config/gateway_file.rs:227`), so on Discord the allowlist is empty and every bot reply fails as an unknown bot with `sent = false`; `send_tagged` is never reached. Documented, not special-cased.
7. Order and what a rejection leaves: validation, remote eligibility, rate limits, then the insert (all in the daemon, nothing stored on rejection); the allowlist check happens only at fetch time in the gateway, and a failure there leaves a `failed` message, not a stored success.
8. Shared queue: bot replies keep `recipient_session = HUMAN_SESSION`, so they share `max_pending_per_recipient` with owner messages; a chatty agent-and-bot exchange can fill it and make an owner message fail `queue_full`. Accepted for now (the sender window of 20 a minute and `human:out` of 30 a minute bound the rate); upgrade trigger: a real `queue_full` for the owner, then a per-recipient-address cap. An agent-and-bot ping-pong is bounded only by the bot inbound budget (6 a minute, 60 an hour per bot) and those two outbound windows.
9. The reply instruction in the bot envelope changes. `Origin::Bot` in `render_envelope` ends `To reply: send_message(to="bot:<name>").` with the actual bot name (it already derives `name` from `from`), replacing `to="human:owner"`; the pinned expected text in `tests/messaging/limits_and_envelopes.rs:266` changes with it. The MCP `to` description stays generic: the envelope is where an agent learns whom to answer.
10. Known ceiling, recorded in the code: the daemon accepts any valid bot name, including one that is not on the allowlist, and the failure shows only later in `message_status`. Upgrade trigger: the gateway reports its allowlist to the daemon (a `GatewayAgents`-style view) if senders hit this often.

## 4. Out of scope

Threads; replying in a channel other than the sender's own; a per-bot outbound limit (the existing sender and `human:out` windows apply); tagging the owner; Discord bots.

Trust-boundary dispositions (agent text now reaches a third-party bot and a public channel): tagging other users or `@channel` through agent text is removed (Slack's client escapes `&`, `<`, `>`, with no link names, `src/slack.rs:478-490`; the tag comes only from the allowlist); a send-only agent addressing a bot is constrained by section 3.1; a ping-pong loop is bounded (section 3.8); the gateway ignores its own posts (`src/slack/watch.rs:320`). A sender cannot tell an unknown bot from a Slack post error: both end `failed` with "the gateway could not send it" (`HumanOutboundDone` carries only a bool).

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass with no warnings.
- Pins first: an agent sends to `bot:majel` and `HumanOutboundNext` returns it with `to = bot:majel`; a gateway with `majel -> UBOT1` returns `Next::Send` with `tag = Some("UBOT1")` in the sender's channel; an unknown bot name reports `sent = false`; a human message is unchanged (`tag = None`); an invalid name fails `unknown_recipient`; a non-remote-enabled sender and a send-only sender are each refused `not_permitted` (abuse case, red on the old code because the address does not exist; the send-only row is a contract on the new rule); the bot envelope names `bot:<name>` as the reply address; a reply during owner presence carries no `owner_present` key; a long reply's split pieces each post with the tag and stay within the Slack length limit; the rate windows count a bot reply; the relay posts every piece of a long reply tagged.
- `git status --short` lists only the files in scope.

## 6. Post-implementation checks

Live test (owner): Majel posts, the session replies with `send_message(to="bot:majel")`, the reply appears in the agent's channel tagged to her, and she answers. Mutants for the tester: tag only the first piece; resolve the wrong bot; skip the eligibility check for bots; deliver a bot reply to the owner path; fail open on an unknown name.

## Review record

Models: architect Claude Sonnet 5.5; consultant, harness claude (its model is not stated in its reports; reviewed 3j3 to 3j5 together); senior developer, planning, working and advisor Gemini 4 Hydrogen (Medium) (single-model agy harness); tester, planning and working opencode-go/deepseek-v4.1-flash (advisor model not exposed). BLOCKED/amend cycles: 0.

| Found at | By (model) | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | bot envelope still told the agent to reply to `human:owner`, so the live test would depend on luck | envelope sentence names `bot:<name>`, test file in scope (engineering) |
| draft review | consultant | `HumanOutboundMessage` literals in three test files outside scope; `Outbound` had no `tag` field in the spec; wiring named the wrong file (`relay.rs:51`, not `commands/gateway.rs`); the Discord path was described wrongly (config rejects `allowed_bots` off Slack) | scope, field and path corrected |
| draft review | consultant | trust boundary: a send-only session could instruct the bot | bot reply needs remote mode `Both` (section 3.1) (engineering; added without a grilling record, told to the owner) |
| draft review | consultant | queue shared with owner messages; ping-pong bound; unknown bot indistinguishable from a post error | recorded as accepted ceilings (sections 3.8 and 4) |
| implementation | senior developer's harness | the developer lost its session context after the ACK, with 12 files of draft in the tree (a late `reset_session`, backlog I30) | assignment re-sent self-contained; the draft was reviewed against the spec; no spec change |
| tester pass | tester | gap M4: a bot reply could skip `remote_ineligible` and no test noticed (authorization path) | closed by `bot_reply_without_a_team_or_active_lease_is_refused_with_not_permitted`, red on the mutant |
| tester pass | tester | gap M3: only one bot in the gateway tests, so resolving the wrong bot was invisible | closed by `gateway_outbound_tags_each_allowlisted_bot_with_its_own_user_id` |
| tester pass | tester | gap M20: nothing pinned that the per-sender window is shared with human sends | closed by `bot_reply_shares_sender_rate_window_with_human_outbound` |
| tester pass | tester | gaps M31/M32: the relay test used a lower bound and ignored the text | exact calls, count, text and order asserted |
| tester pass | tester | M18 (the fetch-time Both recheck) survives | equivalent while `Session.remote` is immutable; becomes a gap if `RemoteMode` ever becomes mutable |
| tester pass | tester | deviation: ran `cargo clean -p a2amx`, which deleted 47.7 GiB from the shared target directory | disclosed by the tester; no code effect; cold builds afterwards |
| architect review | architect | spot-check mutants (skip eligibility for bots, duplicate each tagged post) | both killed by the new tests; no finding |
| architect review | architect | `resolve_outbound_tag` returns `Result<Option<String>, ()>`; the unit error carries no information | accepted: one caller, one failure meaning (not allowed); revisit if a second failure kind appears (engineering, not cs-driven) |

All changes are `engineering`; none was made to satisfy CodeScene. The developer reported one flake while 68 test binaries compiled under load (`tests/discord/gateway_session.rs`, `gateway_4007_and_4009_clear_session_and_grow_identify_gaps`); it passed on the rerun and is recorded in the backlog.
