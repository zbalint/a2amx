# Spec 3j110: relay stub-provider tests share one relay spawn, one message-status wait and one send helper

## 0. Status

LOCKED. Context `a2amx-stub-relay-tests-3j110-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `71b40b5` (spec 3j109 pushed).

Scope (may edit): `tests/relay/main.rs`, `tests/relay/provider_seam.rs`, `tests/relay/bot_reply.rs`, `tests/relay/outbound_and_reconnect.rs` (its two helpers move to `main.rs`; its callers change), `tests/relay/startup_failures.rs` (one `SendMessage` site, L180-L191), `tests/relay/sync_and_members.rs` (the `start_leased_agent` caller at L28 and one `SendMessage` site, L285-L294). Does not touch: any file under `src/`, `tests/common/`, `tests/relay/pairing*.rs`, `docs/` (the architect adds the review record), `tests/human_inbound/`.

Public test seams: the relay's `run`, the daemon client and the stub provider, unchanged.

## 1. Why

`target/scratch/base-3j109/findings.tsv` (434 findings) lists four rows in the relay stub-provider tests: `tests/relay/bot_reply.rs` L32 `start_with_config` Large Method (73 lines) and L135 `relay_posts_every_piece_of_long_bot_reply_with_send_tagged_and_human_with_send` Large Method (76), `tests/relay/provider_seam.rs` L570 `bot_event_while_daemon_broken_posts_one_tagged_unreachable_line_and_human_stays_untagged` Complex Method (cc 9) and L636 `over_limit_bot_burst_posts_one_tagged_refusal_line` Large Method (102).

What the code does today:
- Three places spawn the relay over a `StubProvider` with the same ten statements (`relay_files::load`, a stop oneshot, `tokio::spawn(run(loaded, stub.clone(), Io { stop: .., pair: None }))`): `BotReplyFixture::start_with_config` (`bot_reply.rs:61-77`), `SeamFixture::start` (`provider_seam.rs:254-270`) and the burst test (`provider_seam.rs:671-683`).
- Two places wait for one `Call::EnsureTextChannel` with an `eventually` block: `bot_reply.rs:78-91` and the burst test (`provider_seam.rs:684-693`).
- The burst test's first twelve statements are the `start_leased_agent` steps (`main.rs:188-203`) with a daemon built from `Limits { bot_inbound_per_minute: 1, .. }`; `create_confined_with_team` (`tests/common/mod.rs:84`) uses `Harness::Generic` and `Deliver::Hold`, as `start_leased_agent`'s `create_confined_with_token` call does. Its gateway files (L656-L670) equal `SeamFixture::start`'s (L239-L253), which `write_paired_gateway` (`main.rs:73`) already does in one call (the pairing JSON differs only in `guild_id` vs `workspace_id`, which `Pairing`'s `#[serde(alias = "guild_id")]` reads the same).
- The two long-body tests in `bot_reply.rs` build the same `Vec<(&str, Vec<String>, &str)>` of `SendTagged` calls with the same `filter_map` (L160-171, L285-296).
- The "daemon broken" test's `eventually` closure (L601-L622) holds two `any(matches!(.. if guard && guard))` blocks; `Call` derives `PartialEq`, so each is one `contains` of an exact `Call`.

- `tests/relay/outbound_and_reconnect.rs` already has `send_to_owner(client, subject, message: &str)` (L23, the same `SendMessage`/`Accepted` match with `to` fixed to `human:owner`) and `wait_for_message_state(client, id, state, detail: Option<&str>)` (L38, a 10 s `timeout` over a `yield_now` loop; callers L211, L251, L257, L508, L518 and L212); so the status poll has three copies, not two, and the accepted-id match has eight (`bot_reply.rs` four, `provider_seam.rs` one, `outbound_and_reconnect.rs` one, `startup_failures.rs:180-191`, `sync_and_members.rs:285-294`).
- `main.rs:126-146` `spawn_relay(home, &FakeDiscord)` is the same thirteen statements as the stub spawn with only the provider expression different (`Discord::new(discord.discord_config())`; 11 callers).
- `SeamFixture::start` (L231-L295) is what the burst test rebuilds by hand: the same stub, gateway toml, pairing and team/agent shape, with `Limits { bot_inbound_per_minute: 1, .. }`; the one difference is the agent session (`create_confined_with_team`: `sleep 30`, `create_confined_with_token`: `sh -c` writing the token file, then `sleep 90`); nothing in the burst test reads the token file or depends on the session lifetime.

Alternatives rejected: a table over the four long-body tests (their bodies differ in recipient, config and expected users); moving the `StubProvider` family into `tests/common` (one consumer directory; `AGENTS.md` asks for a seam only where a second user exists); changing the 20 ms status poll into `common::eventually` (an `FnMut` closure cannot hold the `&mut Client`, the 3j109 finding).

## 2. Target shape

1. `tests/relay/main.rs`: (a) `start_leased_agent(team, agent_name, limits: a2amx::messaging::Limits)` builds the daemon with `common::start_confined_daemon_with_limits(limits)`; `bot_reply.rs` and `sync_and_members.rs` pass `Limits::default()` (what `start_confined_daemon()` passes, `tests/common/mod.rs:80-82`). (b) `async fn send_accepted(client: &mut a2amx::client::Client, to: &str, subject: &str, message: &str) -> String`: the `SendMessage` request and the `Accepted` match, panicking with the unexpected response; it replaces `send_to_owner` (deleted) and every inline match listed above. (c) `async fn wait_for_message_state(client, id: &str, state: &str, detail: Option<&str>)`: the loop of `bot_reply.rs:115-132` (20 ms sleep, deadline 10 s instead of 5 s, the named failure message) with `outbound_and_reconnect.rs`'s `detail` filter (`message.state == state && detail.is_none_or(..)`); it replaces `wait_for_state` in `bot_reply.rs`, `SeamFixture::wait_for_state` and the old `wait_for_message_state`; callers without a detail pass `None`. (d) `fn spawn_relay_with<P>(home: &Path, chat: P) -> (oneshot::Sender<()>, JoinHandle<anyhow::Result<()>>)` generic over the provider (bounds as the compiler requires, `P: ChatProvider` plus whatever `tokio::spawn` needs); the existing `spawn_relay(home, &FakeDiscord)` becomes a call of it with `Discord::new(discord.discord_config())` and keeps its signature, so its 11 callers do not change.
2. `tests/relay/provider_seam.rs` (beside `StubProvider`): `StubProvider::tagged_sends(&self) -> Vec<(String, Vec<String>, String)>` (channel, user ids, text of each `SendTagged`, in call order); `pub(super) async fn wait_for_agent_channel(stub: &StubProvider, team: &str, agent_name: &str)` (`eventually` until both `Call::EnsureCategory(team)` and `Call::EnsureTextChannel { category: "cat:{team}", name }` are in `stub.calls()`; the category call always precedes the channel call).
3. `SeamFixture::start(team, agent_name, fail_send_on, limits)` calls `start_leased_agent(.., limits)`, `write_paired_gateway(home.path(), "<its existing gateway.toml text>")`, `spawn_relay_with(home.path(), stub.clone())` and `wait_for_agent_channel`; its two other callers pass `Limits::default()`. `SeamFixture::wait_for_state` and `SeamFixture::send_long` are deleted; their callers (L437, L444, L562, L564) call `send_accepted(&mut seam.agent, "human:owner", "<subject>", &"a".repeat(2050))` and `wait_for_message_state(&mut seam.agent, &id, "<state>", None)`.
4. The burst test (L636) is rebuilt on `SeamFixture::start("burst-team", "burst-agent", None, Limits { bot_inbound_per_minute: 1, ..Default::default() })` and ends with `seam.finish()`; the four events, the sentinel on the unbound channel, the wait for the sentinel's `Send` and the assertion of one tagged refusal line stay (the assertion may compare `stub.tagged_sends()`). The daemon-broken test (L570): the two `any(matches!(..))` blocks become `calls.contains(&Call::SendTagged { .. })` and `calls.contains(&Call::Send { .. })` with the same expected values; its `tagged_count` uses `stub.tagged_sends().len()`.
5. `tests/relay/bot_reply.rs`: `BotReplyFixture::start_with_config` calls `spawn_relay_with(home.path(), stub.clone())` and `wait_for_agent_channel`; the free `wait_for_state` is deleted; the four tests call `send_accepted` and `wait_for_message_state(.., None)`; the two long-body tests use `fixture.stub.tagged_sends()` and compare against `(fixture.channel.clone(), vec![..], partN.clone())` literals.
6. `outbound_and_reconnect.rs`, `startup_failures.rs`, `sync_and_members.rs`: the helper definitions and inline matches named above are replaced by calls of the `main.rs` helpers; nothing else in those files changes.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | `create_confined_with_team` uses `Harness::Generic`, `Deliver::Hold` like `create_confined_with_token` | `tests/common/mod.rs:106-107` | read |
| 2 | `start_confined_daemon()` is `start_confined_daemon_with_limits(Limits::default())` | `tests/common/mod.rs:80-82` | read |
| 3 | `write_paired_gateway` loads a Discord pairing that `relay_files::write_pairing` would write; `Pairing` aliases `guild_id` | `main.rs:73`, `src/relay_files.rs:58-62` | read |
| 4 | `Call` derives `PartialEq`, `Eq`, `Clone`, `Debug` | `provider_seam.rs:12` | read |
| 5 | Only three callers of `start_leased_agent` | `rg -n "start_leased_agent\(" tests` | probed |
| 6 | `wait_for_state` (bot_reply 4 calls, seam 2) and `send_long` (2 calls) have no other callers | `rg -n "wait_for_state\|send_long\(" tests` | probed |
| 7 | Eight `Response::Accepted { id` matches and two status-poll helpers exist in `tests/relay` (consultant m_14185, read) | `rg -n "Response::Accepted \{ id" tests/relay` | probed |
| 8 | `create_confined_with_team` and `create_confined_with_token` differ only in argv (`sleep 30` vs `sh -c` token file, `sleep 90`) and the token wait | `tests/common/mod.rs:84-169` | read |

## 4. Mutation plan (tester)

All isolated. M1 `src/relay.rs:272` or `:295` (the unreachable line post) removed or its bot tag dropped: the daemon-broken test fails. M2 `src/gateway.rs:15` `MAX_CHAT_CHARS` 2000 to 2400: the two long-body tests fail. M3 `start_leased_agent` joins the wrong team: tests of three files fail. M4 `wait_for_message_state` returns at once: a `bot_reply` and an `outbound_and_reconnect` test fail. M5 `wait_for_message_state` ignores `detail`: the two outbound tests that pass `Some(..)` fail. M6 `spawn_relay_with` drops the stop sender: `finish`/`stop` fails after the settle timeout. M7 the burst limit changed from 1 to 6 (test config in the call): the burst test fails. M8 `send_accepted` takes the wrong `to`: tests fail.

## 5. Out of scope

The `String Heavy` / `Low Cohesion` rows elsewhere, `tests/human_inbound/bot_reply.rs`, the `pairing_io` helper, `StubProvider`'s `SendTagged` implementation, `Cargo.toml`, the changelog.

## 6. Acceptance

- `cargo test --test relay` passes twice; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn wait_for_state|fn send_to_owner|fn send_long" tests/relay` shows nothing; `rg -n "fn wait_for_message_state|fn send_accepted|fn spawn_relay_with" tests/relay` shows one hit each in `main.rs`.
- `rg -n "Response::Accepted \{ id" tests/relay` shows one hit (in `send_accepted`).
- CodeScene staged compare against `base-3j109`: the four rows above cleared, nothing added.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: six test files, +233 / -395 lines. `tests/relay/main.rs` 223 to 282 (`spawn_relay_with`, `send_accepted`, `wait_for_message_state`, `start_leased_agent` takes `Limits`), `provider_seam.rs` 742 to 673, `bot_reply.rs` 319 to 215, `outbound_and_reconnect.rs` 515, `startup_failures.rs` 332, `sync_and_members.rs` 382. CodeScene 434 to 429 (staged compare against `base-3j109`): Large Method x2 on `bot_reply.rs`, Complex Method and Large Method on `provider_seam.rs`, String Heavy Function Arguments on `outbound_and_reconnect.rs`; nothing added.

Time: developer about 35 min; tester about 25 min.

Mutants: developer M1-M8, M5 survived. Tester M1-M8 on the candidate and the base, all isolated under `ulimit -u 306`: M1-M4 and M6-M8 killed on both; M5 (detail filter ignored) survived on both (ledger row, gap in a test helper); the `EnsureCategory` wait dropped survived (ledger row, unobservable); `send_accepted` body, `tagged_sends` reversed order killed. Architect: the paired human's unreachable post removed (`src/relay.rs:295`), killed by six tests in four files; file restored by sha256. Architect full run: rc 101 only on the two `attach_cli` attach tests (`client_file_prefix_reaches_attached_session`, `custom_prefix_and_sigwinch_resize_reach_attached_session`, the first a known flake), `cargo test --test attach_cli` alone then passed 64 of 64; every other suite passed.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: `send_to_owner` and `wait_for_message_state` already existed in `outbound_and_reconnect.rs`; the draft's `send_accepted` and status poll duplicated them and claim 7 ("no existing helper") was false | helpers generalised into `main.rs`; scope widened to `outbound_and_reconnect.rs`, `startup_failures.rs`, `sync_and_members.rs` |
| Draft review | consultant | HIGH: the draft's scope said `sync_and_members.rs` was untouched while the `start_leased_agent` change edits its caller; one acceptance grep could not pass (4 hits, not 1) | scope and counts corrected |
| Draft review | consultant | HIGH: `spawn_stub_relay` would repeat `spawn_relay` (13 lines, Sonar duplication risk) | one generic `spawn_relay_with`; `spawn_relay` adapts it |
| Draft review | consultant | MEDIUM: the burst test rebuilds `SeamFixture::start`; `SeamFixture` repeats `write_paired_gateway`; `send_long` would be a one-line pass-through; `tagged_sends` should replace the other filters | folded: burst on `SeamFixture`, `write_paired_gateway`, `send_long` deleted, `tagged_sends` reused |
| Tester pass | tester | M5 survived on the candidate and the base | ledger row |

Change tags: all `engineering`; each removal of a copy is what a senior would do with the second copy in sight. The architect's draft missed the existing helpers because it searched `tests/relay` for `Accepted` but not for the helper names (`fn send_`, `fn wait_for_`, `fn spawn_`); the consultant found them.
