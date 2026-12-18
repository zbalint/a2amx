# Spec 3j101: gateway bot-reply tests use the shared stack and one bot-reply fixture

## 0. Status

LOCKED. Context `a2amx-gateway-bot-reply-tests-3j101-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `4070dbb` (spec 3j100 pushed).

Scope (may edit): `tests/gateway_bot_reply.rs` only. Does not touch: `tests/common/`, `src/`, any other test file, `docs/`.

## 1. Why

`tests/gateway_bot_reply.rs` (350 lines, 5 tests, one CodeScene Large Method: the first test, L17, 83 lines). Four of its five tests repeat one setup: start a confined daemon, connect an admin client, make a fixture directory, create a `Both`-mode agent with a token, pair the gateway client, connect the agent's sender client, build a `Gateway` with the allowed bots, bind `CCHAN1` (all but the unknown-bot test). Spec 3j100 put that stack (`Stack::start`, `agent`, `pair`, `gateway`, `shutdown`) in `tests/common/gateway_stack.rs`. The first test also writes the send-and-parse-`Accepted` match twice, and the first and fourth write `assert_eq!(gateway.outbound(..), Next::Send(Outbound{..}))` then `outbound_done` three times.

Alternatives rejected: splitting the first test into a bot and a human test (its second half pins that a tag does not leak onto the next message from the same gateway; the 83 lines are setup, not behaviour); a table over the four tests (loses the per-behaviour names); touching the standalone fake-daemon test (it has no confined stack).

## 2. Target shape (the consultant attacked it; settled)

Same shape as `AwayFixture` in `tests/gateway_away_tags.rs` (spec 3j99): the test owns the `Stack` and shuts it down itself; the fixture holds the clients.

File-local, in `tests/gateway_bot_reply.rs`:

- `struct BotReply { daemon: Client, gateway: Gateway, sender: Client }` built by `async fn bot_reply(stack: &mut Stack, allowed: &[(&str, &str)]) -> BotReply`: `stack.agent("gw-bot-agent", RemoteMode::Both, "gw-bot-team")` (its sender client becomes `sender`), then `stack.pair("gw-bot-team")` (after the agent; it becomes `daemon`), then `stack.gateway().with_allowed_bots(..)` with the pairs turned into owned strings. The channel is not bound.
- `fn bind(&mut self)` on `BotReply` binds `CCHAN1` to `gw-bot-agent@host-a` (called by the three tests that bind; the unknown-bot test does not).
- `async fn send(&mut self, to: &str, subject: &str, message: &str) -> String`: the `Accepted` match, one place. (`gateway_away_tags.rs` has `send_to_human`, which fixes the subject; these tests need `"reply"` in the first test, so this copy takes the subject. Moving both into `tests/common` is a later spec; deliberate here because `tests/common` and the away-tags file are out of scope.)
- `async fn expect_sent(&mut self, expected: &Outbound)`: asserts `gateway.outbound(&mut daemon) == Next::Send(expected.clone())`, then `outbound_done(&mut daemon, &expected.id, true)`. (Same job as the sibling's `expect_sent(gateway, daemon, &Outbound)`, same name and by reference; `Outbound` and `Next` derive `Clone`, `PartialEq`, `Eq`, `Debug`, `src/gateway.rs` L33, L41.) Used by the first test twice and the multi-bot loop once.
- Each stack test starts with `let Some(mut stack) = Stack::start().await else { return };` (the confined-daemon gate), ends with `stack.shutdown().await`.

The four stack tests keep their names and every assertion and literal except the agent and team names (the four `gw-*-agent` and `gw-*-team` pairs become `gw-bot-agent` and `gw-bot-team`: each test has its own daemon, so the names never met; no assertion, piece, tag, state file or port depends on them, read at L47, L194, L259 for the bind strings). The standalone fake-daemon test is unchanged.

Declared change: setup order. The base pairs the gateway client first and connects the sender afterwards (L33-37); the shared `Stack::agent` connects the sender when it creates the agent, so the sender is connected before the pairing. 3j99 and 3j100 shipped the same order. Import pruning: `Harness`, `create_confined_with_token`, `gateway as gateway_client`, `issue_and_redeem`, `start_confined_daemon`, `team_scope` go; `use common::gateway_stack::Stack;` comes in; the fake-daemon test keeps `wire`, `HumanOutboundMessage`, `Request`, `Response`, `TcpListener`, the tokio io traits and `Gateway`.

## 3. Out of scope

Everything outside the one file, the fake-daemon test, assertion changes, a split of any test.

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo test --test gateway_bot_reply -- --list` lists the same 6 entries as at the base (5 tests plus the common fake_discord test: the developer reads the base list first), all passing.
- Staged `scripts/codescene-count.sh compare` against `target/scratch/base-3j99` (this file is unchanged since that scan): the Large Method cleared; no finding added, or each added one dispositioned on merit.
- Full `cargo test --no-fail-fast` once.
- Tester pass: read the diff; run the suite twice; mutants on `src/gateway.rs` outbound tag selection (bot tag removed, tag from the wrong bot, the unknown-bot drop `sent=false` flipped, `MAX_CHAT_CHARS` split limit) in a scratch copy; each must fail one of the five tests, survivors named.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 5 tests plus the repeated setup | `tests/gateway_bot_reply.rs` L16-350 | read |
| the first test is the only Large Method (83 lines, L17) | `target/scratch/base-3j99/findings.tsv` | probed |
| the base already creates the agent with `create_confined_with_token` and `Harness::Generic` | `tests/gateway_bot_reply.rs` L23-31 | read |
| `Stack::agent` passes `Harness::Generic` and no deliver, the same as the base; `Stack::gateway` builds `gateway-seen.json`, `UOWNER`, `CCTRL` | `tests/common/gateway_stack.rs` L51-75, `tests/gateway_bot_reply.rs` L23-31, L40-46 | read |
| `Outbound` and `Next` derive `Clone`, `PartialEq`, `Eq`, `Debug` | `src/gateway.rs` L33, L41 | read |
| only one fake_discord test is added by `tests/common` (6 list entries) | `tests/common/fake_discord.rs` L22 | probed |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: `tests/gateway_bot_reply.rs` 350 to 227 lines, same 5 tests plus the common fake_discord entry (6 listed). CodeScene 465 to 464: the Large Method (83 lines at L17) cleared, nothing added. Advisory file score 10.00.

Time: developer about 30 min (including a full `cargo test --no-fail-fast`); tester about 40 min.

Mutants: developer 1 (bot tag disabled, killed by three tests). Tester 9 plus 2 on the new helpers: G1 no bot tag, G2 wrong bot id, G3 unknown-bot drop acknowledgement, G5 human message tagged, `expect_sent` without `outbound_done`, `send` ignoring the subject: killed. Survivors, all also surviving on the base copy of the file: G4a/G4b `MAX_CHAT_CHARS` 2000 to 2001 and to 1999, and G6 exact bot lookup replaced by a prefix match (`name.starts_with(bot)`). No test has an exact boundary body for the split, and none sends to a bot whose name extends an allowed bot's name. Both are gaps on the outbound message-delivery path, recorded in `docs/verification-debt.md`; the owner decides whether they stay open.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | MED: the draft left the fixture's drop order to the developer and had `BotReply` own the `Stack` (a one-line `shutdown` pass-through) | sibling `AwayFixture` shape: the test owns the `Stack` (architect miss) |
| Draft review | consultant | MED: `send` and `deliver` duplicated `send_to_human` and `expect_sent` in the away-tags file without saying so | spec names the deliberate local copy (subject parameter; `tests/common` out of scope) and uses the sibling name and `&Outbound` (architect miss) |
| Draft review | consultant | LOW: the setup-order change (sender connected before pairing) was undeclared; the import pruning was not listed | declared and listed |
| Implementation | developer | the full run had one `tests/presence` failure (`viewer_attach_keeps_input_read_only_while_sizing_session`, size 80x20 vs 100x30) | passed standalone 29/29: a timing flake under load, recorded |
| Tester pass | tester | the first Cargo runs inherited a stale `CARGO_TARGET_DIR` (`target/scratch/3j79-target`) and were not credited; one cleanup command referenced a missing backup | reran with `env -u CARGO_TARGET_DIR`; no shared-checkout impact |
| Tester pass | tester | G4 and G6 survive (also on the base) | ledger rows, gap on the delivery path |

Change tags: the `BotReply` fixture, `bot_reply`, `send` and `expect_sent` are `engineering` (one setup instead of four, the Large Method cleared by removing the repeated setup). No cs-driven change.
