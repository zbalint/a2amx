# Spec 3j98: gateway bot tests get a shared confined stack, a bot conversation fixture and focused tests

## 0. Status

LOCKED. Context `a2amx-gateway-bots-tests-3j98-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `323f82d`.

Scope (may edit): `tests/gateway_bots.rs` only. Does not touch: any `src/` file, `tests/common/` (it already holds `create_confined_with_team`, `issue_code`, `issue_and_redeem`, `gateway` and `start_confined_daemon_with_limits`), `tests/gateway.rs` (spec 3j97 gave it its own `Stack`; the two files stay independent test binaries), `docs/` (the architect adds the review record and ledger rows).

## 1. Why

`tests/gateway_bots.rs` (435 lines, 5 tests: 4 `#[tokio::test]`, 1 `#[test]`) has CodeScene findings (`target/scratch/base-3j97/findings.tsv`): Large Method at L92 (70 lines), L172 (134) and L348 (85), and Excess Number of Function Arguments at L24 (`bot_event`, 5 arguments; pre-existing, out of scope). Causes, probed with `rg -c`:
- the confined-daemon gate `start_confined_daemon_with_limits(..).await else { return }` is spelled 4 times, the admin connection plus fixture directory plus `create_confined_with_team(.., Some(RemoteMode::Both), Some(team_scope(..)))` 4 times, `daemon.shutdown().await.unwrap()` 4 times;
- the pairing (`gateway_client(dir.path(), daemon.addrs()[0])`, then `issue_and_redeem` in 2 tests) and `Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into())` (6 times, 2 of them with `.with_notice_interval(..)`);
- 14 `.inbound_bot(&mut daemon_gateway, ..).await.unwrap()` calls and 10 `Tagged { user_id, text }` literals, each assertion 8 to 12 lines;
- `bot_refusals_and_unbound_lines_are_tagged_and_rate_limited_per_bot_and_channel` (134 lines) holds two unrelated scenarios (unbound channels; a bound channel with rate refusals, two bots, the interval, and a mention);
- `bot_non_rate_refusals_and_unexpected_response_fallback_use_exact_lines` (85 lines) runs a real daemon and then a hand-written fake daemon over a socket; the second part needs no daemon.

Alternatives rejected: sharing `Stack` with `tests/gateway.rs` through `tests/common` (two fixtures with different shape: this file has bots and `Tagged` lines); a table over the bot lines (each step has its own channel, id and expected line); splitting the bound-channel test further (steps 2 to 8 are one limiter sequence and the base pins them in order).

## 2. Target shape (the consultant attacks this)

File-local items (field order matters for drop order):

- `struct Stack { fixture: TempDir, admin: Client, daemon: Daemon, dir: TempDir }` (daemon dropped before the state directory) with `async fn start(limits: Limits) -> Option<Stack>` (the gate, `Client::connect(dir.path())`, the agent directory), `async fn agent(&mut self, name: &str, team: &str)` (`create_confined_with_team(&mut self.admin, self.fixture.path(), name, Some(RemoteMode::Both), Some(team_scope(team)))`), `async fn client(&self) -> Client` (`gateway_client(self.dir.path(), self.daemon.addrs()[0])`), `async fn pair(&mut self, team: &str) -> Client` (`client()` then `issue_and_redeem`; runs after `agent`), `fn gateway(&self) -> Gateway` (`Gateway::new(gateway_state(self.dir.path()), "UOWNER".into(), "CCTRL".into()).unwrap()`) and `async fn shutdown(self)`.
- `struct Conversation { gateway: Gateway, daemon: Client }` with `async fn say_bot(&mut self, event: Event) -> Option<Tagged>` (`self.gateway.inbound_bot(&mut self.daemon, event).await.unwrap()`) and `async fn say(&mut self, event: Event) -> Option<String>` (`self.gateway.inbound(&mut self.daemon, event).await.unwrap()`). The tests that call `bot_notice` directly use `convo.gateway`.
- `async fn paired_conversation(stack: &mut Stack, name: &str, team: &str, notice: Option<Duration>) -> Conversation`: `stack.agent(name, team)`, `let daemon = stack.pair(team)`, `stack.gateway()` (with `.with_notice_interval(d)` when `notice` is `Some(d)`), `bind_channel("CCHAN1".into(), format!("{name}@host-a"))`, `Conversation { gateway, daemon }`. The dedup test (`notice: None`) and the bound-channel test (`Some(500 ms)`) both use it, so the split does not leave two copies of that setup.
- `fn tagged(user_id: &str, text: &str) -> Option<Tagged>` (the expected value, used 10 times, every `Tagged { .. }` literal including the two in the default-interval test) and two constants for the lines that repeat: `NOT_LINKED = "that channel is not linked to a running agent"` and `LIMIT_REACHED = "not delivered: bot message limit reached, wait before sending more"`.

Test layout (7 tests; `gateway_state`, `bot_event`, `human_event` stay as they are):

- `bot_event_in_control_channel_is_dropped_and_does_not_redeem_code_or_notify`: on `Stack` and `Conversation`; the code is issued with `issue_code(&mut stack.admin, ..)`, the daemon client comes from `stack.client()`; `stack.agent("ctrl-bot-agent", "ctrl-bot-team")` must run before `issue_code` (a lease code for a team with no remote member is refused); every assertion and literal stays.
- `inbound_ignores_bot_events_without_consuming_id_and_redelivery_does_not_spend_window`: on `Stack::start(Limits { bot_inbound_per_minute: 1, ..Limits::default() })` and `paired_conversation(&mut stack, "dedup-bot-agent", "dedup-bot-team", None)`; the dead `let _ = Deliver::Hold;` and the `Deliver` import go (declared change: they pin nothing; clippy confirms the import is otherwise unused).
- `bot_refusals_and_unbound_lines_are_tagged_and_rate_limited_per_bot_and_channel` splits into `bot_unbound_channel_lines_are_tagged_per_channel` (setup: `Stack::start(Limits::default())`, `stack.client()`, `stack.gateway().with_notice_interval(500 ms)`, no agent, no pairing and no bind, because an unbound channel sends no daemon request (`src/gateway.rs` L172-185); steps 1 and 7 of the base: `CUNBOUND` id 1 then `CUNBOUND2` id 7 for `UASSIST99`, both tagged `NOT_LINKED`, with the 500 ms notice interval; the id numbers stay) and `bot_rate_refusals_are_tagged_once_per_interval_per_bot` (`Stack::start(Limits { bot_inbound_per_minute: 1, ..Limits::default() })` and `paired_conversation(&mut stack, "limit-bot-agent", "limit-bot-team", Some(500 ms))`; steps 2 to 6, the 520 ms sleep, step 8 and the human mention step 9, which stays here because it needs the same bound channel and does not depend on the limiter (a human message has its own rate limit), in the base order and with the base ids 2 to 6, 8, 9).
- `default_notice_interval_suppresses_at_599s_and_allows_at_601s` (plain `#[test]`, unchanged except `tagged` where it fits).
- `bot_non_rate_refusals_and_unexpected_response_fallback_use_exact_lines` splits into `bot_non_rate_refusals_use_exact_lines` (the missing agent and the no-lease recipient; `Stack`, `agent("no-lease-bot", "no-lease-bot-team")` with no pairing, notice interval `Duration::ZERO`) and `bot_unexpected_response_uses_the_fallback_line` (the fake daemon socket and its two-request loop, unchanged; no real daemon; its own `tempfile::tempdir()` for the gateway state file).

Behaviour preserved: every assertion and literal. Declared changes: the two splits (the fallback test no longer reuses the stopped daemon's state directory; the unbound test no longer shares a limiter with the bound test; the fallback test no longer starts a confined daemon, so it runs on a host without `bwrap` where the base returned early); the removed dead line and import.

## 3. Out of scope

`src/gateway.rs`, `tests/common`, `bot_event`'s five parameters (a struct for them would be a design change for four call-site shapes; the finding is recorded, not cleared), the other `tests/gateway*.rs` files.

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo test --test gateway_bots -- --list`: 5 base tests, two replaced by two each: 5 - 2 + 4 = 7 tests.
- `cargo test --test gateway_bots` passes; full `cargo test` once.
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j97 CAND` (remove the candidate output directory first): the three Large Methods cleared; any added finding dispositioned on merit.
- Tester mutation check (scratch snapshot, AGENTS.md bounds): `src/gateway.rs` `inbound_bot` (bot guard, `record_id`, control-channel return, unbound line), `bot_notice` (control channel, key, interval compare, `insert`), `bot_refusal_line` mapping and the fallback line; survivors rerun on the base file and the whole test binary.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 5 tests (4 tokio, 1 plain), 435 lines | `tests/gateway_bots.rs` | probed `rg -n` |
| findings: Large Method L92, L172, L348; String Heavy none; Excess Arguments L24 | `target/scratch/base-3j97/findings.tsv` | probed |
| `inbound_bot` returns `None` for a non-bot event, drops control-channel events after `record_id`, tags `NOT_LINKED` for an unbound channel | `src/gateway.rs` L158-187 | read |
| `bot_notice` windows are keyed by (bot, channel) | `src/gateway.rs` L189-207 | read |
| `Gateway::new(` 6, `start_confined_daemon_with_limits(` 4, `bot_event(` 15 and `human_event(` 5 (lines matching, each includes the definition), `.inbound_bot(` 14 (13 on `daemon_gateway`, 1 on `fake_client`), `Tagged {` 10, `Deliver` 2 (the import and one dead line) | `tests/gateway_bots.rs` | probed `rg -c` |
| `pair` must follow the team's agents (lease code refused for a team with no remote member) | `src/daemon/remote.rs` L162-209 | read (consultant and 3j97) |
