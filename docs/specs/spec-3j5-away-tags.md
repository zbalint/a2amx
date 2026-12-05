# Spec 3j5: owner-bound chat messages carry configured user and bot tags while the owner is away

## 0. Status

LOCKED. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, after specs 3j3 and 3j4 are committed (all three touch `HumanOutboundMessage`, `Outbound` and the gateway outbound path). Context: `a2amx-slack-bots`.
Developer: senior.

**Scope (may be edited):**
- `src/config/gateway_file.rs`, `src/config.rs` (two new `gateway.toml` keys, validation, `config show` rows, the commented template);
- `src/wire.rs` (`HumanOutboundMessage` gains `owner_away` and `sender_receives`), `src/daemon/admission.rs` (`human_outbound_next` sets both);
- `src/gateway.rs` (`Gateway` holds the away-tag settings through a builder method like `with_notice_interval` and 3j4's allowlist builder, `Gateway::new` keeps its signature; the private `render_outbound` builds the tag list; `Tagged` is unchanged), `src/chat.rs` (`ChatProvider::send_tagged` takes a list of user IDs), `src/slack.rs` (`send_tagged` and `send_tagged_blocking` take the list), `src/discord.rs` (the stub signature), `src/relay.rs` (post with the list; resolve the owner and bot IDs when building the `Gateway`);
- tests: new `tests/gateway_away_tags.rs`, `tests/config.rs` (the keys, the `config show` rows at 561-597 and 614/629 that pin sources, the template test at 453-463), `tests/daemon_cli/daemon_lifecycle.rs` (the pinned `config show` output at 413-423), `tests/slack/bots.rs` (the `send_tagged` pin at 277-295 and a multi-tag pin), `tests/relay/provider_seam.rs` (the only test `ChatProvider` impl at line 82; its `Call::SendTagged { user_id }` record at 23, 596 and 722 changes shape), 3j4's `tests/gateway_bot_reply.rs` and its new `tests/relay/` file (their `tag` assertions become `tags`), and every test file with a `HumanOutboundMessage { .. }` literal that stops compiling (the developer greps `HumanOutboundMessage {` in `tests/`);
- docs: `docs/remote-messaging.md`, `docs/configuration.md`, `docs/architecture.md` (`gateway`, `slack`, `config` rows).

**Does not touch:** `src/daemon.rs` (`owner_cause` stays), `src/slack/watch.rs`, `src/mcp.rs`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/backlog.md` (the architect adds rows), `.semgrep/`, `scripts/`.
Public test seams: `a2amx::gateway::{Gateway, Next, Outbound}`, `a2amx::config::{load_gateway, show_gateway}`, `a2amx::client::Client` against a real daemon (presence through an attach, as `tests/presence` does), the `ChatProvider` stub in `tests/relay`.

## 1. Why

Owner request (2026-12-05, chat): when the owner is away, every message that a2amx sends to Slack should start with a tag of the owner and of the owner's assistant bot, like `@zbalint @majel Test message`, so the owner's phone notifies and the assistant is woken (a bot reads only the channel, and Slack's notification and the bot's mention rule both key on the tag). It must be configurable.

**Trust boundary (consultant review):** a tag hands an agent's text to a bot that acts with the owner's authority. Spec 3j4 refuses a reply to a bot from a send-only session for that reason, so the away tags apply the same gate: the owner tag is safe for any eligible sender, the bot tags are added only when the sender can also receive remote messages (remote mode `Both`). An agent-and-bot loop (the bot answers a tagged message, the agent answers the owner, which is tagged again) is bounded only by the bot inbound budget (6 a minute, 60 an hour) and the sender and `human:out` windows.

**Owner decisions** (2026-12-05, chat): which bots are tagged is a named list in config (names from `[[allowed_bots]]`); "away" is the per-sending-session presence the daemon already tracks (attached or within the `owner_away` grace period means present), judged at post time; only messages to `human:owner` get the tags; off by default.

**Reasoning:** the daemon is the only place that knows presence, and it already knows it per sender when the gateway fetches the next outbound message, so it sets one boolean on the wire message; the gateway alone knows the Slack IDs (the paired author, the allowlist), so it builds the tags. A post-time judgement matches the owner's wording ("when a2amx detects I am away") better than an accept-time one: a message queued while the owner was at the desk is posted after they left.

Alternatives rejected: the daemon prefixing the text (it does not know user IDs and would put Slack syntax in message bodies and `message_status`); tagging at accept time (stale if the queue waits); tagging every message regardless of presence (a ping for a message the owner is already reading); one tag key per bot (a list is the same cost).

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `human_outbound_next` builds `HumanOutboundMessage { id, from, subject, body }` from the oldest pending human-bound message after the eligibility recheck; after spec 3j4 it also has `to`. | `src/daemon/admission.rs:318-355` | read (3j4 field is a dependency, not on the tree) |
| `owner_cause(session_id, now)` returns the presence cause and away seconds for a session; `None` means away. | `src/daemon.rs:160-173` | read |
| `Gateway` holds `paired_author` (the paired user's chat ID) and, after 3j4, the allowlist `name -> user_id`; `render_outbound` builds the post text from subject and body. | `src/gateway.rs:50-60`, `:314-328` | read |
| `ChatProvider::send_tagged(channel, user_id, text)` has three implementations (Slack, Discord stub, the test impl `tests/relay/provider_seam.rs:82`); Slack formats `<@{user_id}> {text}` with the text escaped and `parse=none`, `link_names=false`, and validates the ID. | `src/chat.rs:23-27`, `src/slack.rs:154-167,267-277,421-423`, `src/discord.rs:365` | read |
| The relay builds the `Gateway` with `paired_author` at `src/relay.rs:51` where `loaded.config.allowed_bots` is in hand. | `src/relay.rs:45-60` | read |
| `gateway.toml` keys: a flat struct with `deny_unknown_fields`, validated, shown in `config show` with a template; `allowed_bots` is a table array and must be last. | `src/config/gateway_file.rs:66-135`, spec 3j2 | read |
| `Provider::valid_user_id` validates a Slack ID (`U` or `W` prefix) and a Discord ID. | `src/config/gateway_file.rs:40-48` | read |

Not yet verified (read at implementation): the exact `config show` rows and template layout for the new keys (the pinned output is `tests/daemon_cli/daemon_lifecycle.rs`); every `HumanOutboundMessage` and `send_tagged` call site in `tests/` (the developer lists them).

## 3. Behaviour

1. Two keys in `gateway.toml`, before the `[[allowed_bots]]` tables: `away_tag = false` (default; `true` turns the feature on) and `away_tag_bots = []` (names; each must match an `[[allowed_bots]]` name, else the file is rejected naming the unknown bot and listing the known ones; a duplicate name is rejected; a non-empty list with `away_tag = false` is accepted and inert). `config show` lists both after the existing rows and before `allowed_bots`, as `away_tag = false  (default)` and `away_tag_bots = []  (default)`, with the file source when set. The template's example values are `false` and `[]` (`tests/config.rs:453-463` un-comments every template line before `# [[allowed_bots]]` and loads it under the default provider, so an example must load on Discord).
2. `HumanOutboundMessage` gains `owner_away: bool` and `sender_receives: bool` (both `#[serde(default)]`, false). `human_outbound_next` sets `owner_away` to `owner_cause(sender_session, now).is_none()` (a session that never attached is away) and `sender_receives` to whether the sender's remote mode is `Both` (`session.remote()`, `src/daemon/remote.rs:272-281`), for the sender of the fetched message, at fetch time. A message held by the gateway across a `NeedChannel` wait or a daemon reconnect keeps the values it was fetched with; this staleness is accepted.
3. `render_outbound` (private, called by `Gateway::outbound`) returns an `Outbound` whose `tags` list is, in three cases: a message to a bot (3j4): `[that bot's user_id]`; a message to `human:owner` with `away_tag` on and `owner_away`: `[paired_author]`, followed by the `user_id` of each `away_tag_bots` entry in config order when `sender_receives` is true; anything else: empty. The pins therefore go through `Gateway::outbound` against a real daemon or a scripted daemon client, the public seam.
4. `Outbound` carries `tags: Vec<String>` (3j4's `tag: Option<String>` becomes the same list; 3j4's pins in `tests/gateway_bot_reply.rs` and its relay test change from `tag` to `tags`). The relay posts every piece with `send_tagged(channel, &tags, text)` when `tags` is not empty, else with `send`. `Relay::post_tagged` (the 3j2 refusal and unreachable notices, and 3j4's path) keeps `Tagged { user_id, text }` and passes `std::slice::from_ref(&tagged.user_id)`, so `tests/gateway_bot_*.rs` pins of `Tagged` stay as they are.
5. `ChatProvider::send_tagged` takes `user_ids: &[String]` (the signature is extended, not a second method). Slack posts `<@U1> <@U2> text`, validating every ID; an invalid ID fails the post with the existing `Invalid("user_id")`, and an empty slice is an error (the relay never calls it that way). `send_tagged` runs no length or empty-text check; pieces are at most 2000 characters before escaping, so this is harmless today. Discord keeps its "not supported" stub.
6. Discord: `away_tag = true` on a Discord gateway is rejected at load (the tagged post is not supported there), as `allowed_bots` already is; `away_tag = false` loads on any provider.
7. Every piece of a split message carries the tags (a piece without them would neither notify nor wake).
8. Order and failure: the daemon sets `owner_away` only at fetch; a failed post reports `sent = false` as today and the message is not retried with different tags.

Instance walk: owner attached to session A, session B messages `human:owner`: B's presence is per session (3ef), so B is away and the tags apply; the message to the owner is also on screen in A. This is the spec's per-session rule (owner decision), not a defect. Instance: `away_tag = true`, `away_tag_bots = ["majel"]`, owner away, session mode `Both`, agent sends `Test message` with the subject `remote message` (`messaging::HUMAN_SUBJECT`, rendered as the body alone): the post is `<@UOWNER> <@UMAJEL> Test message`.

## 4. Out of scope

Tagging inbound refusal lines; Discord; a bot-reply tag change; per-channel or per-agent tag settings; tagging when a message is only queued and never posted; mentions of `@here` or `@channel`.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass with no warnings.
- Pins first: config rows and rejection of an unknown bot name and of `away_tag` on Discord; the daemon sets `owner_away` true after the owner detaches (the test sets a short `owner_away` period; the default grace is 1 minute) and false while attached, and `sender_receives` false for a send-only session (a real daemon, `tests/presence` style); a send-only sender's owner-bound message gets the owner tag and no bot tag (abuse case, red on the old code where nothing is tagged at all); a bot reply gets no away tags; `Gateway::outbound` returns the exact tag list for owner away, owner present, feature off, bot-bound message; every piece of a long message is tagged; Slack formats two tags in order and fails on an invalid ID.
- `git status --short` lists only files in scope.

## 6. Post-implementation checks

Live test (owner): set `away_tag = true` and `away_tag_bots = ["majel"]`, detach, have an agent message `human:owner`, and read the channel post and Majel's reaction. Mutants for the tester: tag when present; tag a bot-bound message; drop the owner tag; reverse the order; tag only the first piece; read presence at accept time instead of fetch time.

## Review record

Models: architect Claude Sonnet 5.5; consultant, harness claude (its model is not stated in its reports; consulted for specs 3j3 to 3j5 together); senior developer, planning, working and advisor Gemini 4 Hydrogen (Medium); tester, planning, working and advisor opencode-go/deepseek-v4.1-flash (OMP advisor automatic). BLOCKED/amend cycles: 0.

| Found at | By (model) | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | a bot tag handed an agent's text to a bot acting with the owner's authority for a send-only session | bot tags only when the sender's remote mode is `Both` (`sender_receives` on the wire), engineering |
| draft review | consultant | the template example must load on Discord (`tests/config.rs` un-comments it); the wire literals in tests break | template example is `false`/`[]`; scope lists the test files, engineering |
| implementation | architect | `next_eligible_human` returned a four-element tuple | replaced by the `HumanBound` struct (engineering; architect read) |
| tester pass | tester | survivor M25: the Slack invalid-ID tests asserted only `is_err()`, so `Transport("user_id")` passed | both tests assert `Invalid("user_id")`; shown red on the mutant |
| tester pass | tester | fetch-time versus accept-time presence unpinned (no cross-case test) | `human_outbound_next_reads_owner_away_at_fetch_time_after_detach`, shown red on an accept-time mutant |
| architect review | architect | process deviation: `git checkout -- src/gateway.rs` after a spot mutant wiped the developer's uncommitted changes | developer re-applied them identically; diff re-read and checks rerun (architect miss: restore by checksum, never by checkout) |

All changes are `engineering`; none was made to satisfy CodeScene. The red phase the developer reports is weak (a compile failure on the missing field); the tester's mutation kills stand in for it. Equivalent or unobservable: `resolve_outbound_tags` returns `None` for an unreachable store state, and the relay's silent drop of an unknown away name is unreachable because config rejects it first. Not live-tested: the Slack post and whether a daemon-written tag wakes the bot (owner live test, section 6).
