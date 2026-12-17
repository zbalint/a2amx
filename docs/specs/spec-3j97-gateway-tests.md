# Spec 3j97: gateway tests get a shared confined stack, a conversation fixture and focused tests

## 0. Status

LOCKED. Context `a2amx-gateway-tests-3j97-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `274a610`.

Scope (may edit): `tests/gateway.rs` only. Does not touch: any `src/` file, `tests/common/` (it already holds `create_confined_with_team`, `create_confined_with_token`, `issue_and_redeem`, `gateway` and the daemon starters), `docs/` (the architect adds the review record and ledger rows).

## 1. Why

`tests/gateway.rs` (930 lines, 15 tests: 13 `#[tokio::test]`, 2 `#[test]`) has CodeScene findings (`target/scratch/base-3j96/findings.tsv`): Large Method at L73 (119 lines), L195 (85), L406 (70) and L479 (121), and three Code Duplication findings at L660, L726 and L790 (the three outbound tests). Causes, probed with `rg -c`:
- the confined-daemon gate is spelled 15 times (13 `start_confined_daemon().await else`, 2 `start_confined_daemon_with_limits`) in 13 tests, and `daemon.shutdown().await.unwrap()` 15 times (one of them mid-test, L611);
- the pairing (`gateway_client(dir.path(), daemon.addrs()[0])` then `issue_and_redeem(..)`) is spelled 11 times in 9 tests, and `Gateway::new(gateway_state(dir.path()), "owner".into(), "control".into())` 10 times in 8 tests;
- 10 inbound assertions end in `.as_deref(), Some(line)` (six tests) and 10 in `.unwrap(), None` (six tests), each 10 to 14 lines;
- `gateway_maps_rate_queue_and_exited_refusals` (121 lines) is three unrelated daemons in one test (rate limit, pending queue, exited recipient);
- the three outbound tests repeat the token agent creation, the `sender` client, the `SendMessage` to the human session and the `NeedChannel` fetch; give-up and unlisted also repeat the ten-line "message is undeliverable with detail" block.

Alternatives rejected: moving the fixtures to `tests/common` (used by this file only); a table over the four refusal messages (the four bind different channels to different agents and two need a specific body); splitting the agents test (one listing outcome, one assertion set).

## 2. Target shape (the consultant attacks this)

File-local items (field order matters for drop order):

- `struct Stack { fixture: TempDir, admin: Client, daemon: Daemon, dir: TempDir }` (a panic drops in this order, daemon before the state directory, as the base locals do) with `async fn start() -> Option<Stack>` and `async fn start_with(limits: Limits) -> Option<Stack>` (the gate, `Client::connect(dir.path())`, the agent directory), `async fn pair(&mut self, team: &str) -> Client` (`gateway_client(self.dir.path(), self.daemon.addrs()[0])` then `issue_and_redeem(&mut self.admin, &mut client, team)`; it must run after every agent of the team exists, because the daemon refuses a lease code for a team with no remote-enabled member and redeem snapshots the members), and `async fn shutdown(self)` (`self.daemon.shutdown().await.unwrap()`; the other fields drop at the end as in the base). `Stack` has no `Drop`.
- Tests that do not use `Stack` and keep their raw gate and bodies unchanged: `gateway_persists_before_reporting_daemon_unreachable` (L603: it shuts the daemon down mid-test and keeps using the state directory), `gateway_state_file_is_owner_only_after_write` (L636), `gateway_control_channel_rejects_near_miss_lease_codes` (L909) and the control-channel test (L357: it uses `issue_code`, not `issue_and_redeem`), and the two plain `#[test]`s.
- `struct Conversation { gateway: Gateway, daemon: Client }` with `fn new(stack: &Stack, owner: &str, daemon: Client) -> Self` (`Gateway::new(gateway_state(stack.dir.path()), owner.into(), "control".into()).unwrap()`) and `async fn say(&mut self, event: Event) -> Option<String>` (`self.gateway.inbound(&mut self.daemon, event).await.unwrap()`). Callers write `convo.say(event("not-permitted", 1, "owner", "text")).await.as_deref()`; the bot test reuses it with its bot event. The restart test builds the second `Gateway` over the same state file and assigns it to `convo.gateway` (the fields are visible in the file). The dedup tests pass `"paired-owner"`.
- Outbound: `struct Outbound { session: String, sender: Client }`, `async fn outbound_agent(stack: &mut Stack, name: &str, team: &str) -> Outbound` (`create_confined_with_token(.., Some(RemoteMode::Send), Some(team_scope(team)), Harness::Generic, Some(Deliver::Hold))`, `Client::connect_addr(stack.daemon.addrs()[0], token.trim())`; it runs before `pair`), `async fn send_to_human(sender: &mut Client, subject: &str, body: &str) -> String` (the `SendMessage` to `HUMAN_SESSION` and the `Accepted` id; message ids are `String`), `async fn expect_held(convo: &mut Conversation, id: &str, address: &str) -> GatewayAgent` (the `NeedChannel` fetch, `held_id == id` and `agent.address == address`; callers: give-up and unlisted; the first outbound test keeps its inline fetch because it has a different panic text, no address assertion and binds the channel from `agent.address`) and `async fn expect_undeliverable(admin: &mut Client, id: &str)` (find the message by id, `state == "undeliverable"`, `detail == Some("the gateway could not send it")`; callers: give-up and unlisted).

Test layout:

- `gateway_agents_lists_only_running_confined_leased_remote_agents` (L73): the four `create_confined_with_team` calls become one loop over a table of `(name, mode, team)` rows (`eligible-both`/Both/`eligible-team`, `eligible-send`/Send/`eligible-team`, `no-lease`/Both/`unleased-team`, `no-remote`/None/`eligible-team`); the unconfined request with its team mutation stays inline; the exited-remote request is built with `..NewSession::default()` for the fields the base spells as `[]`/`None` (declared change, same values); `async fn wait_until_exited(state_dir: &Path, session: &str)` replaces the `eventually` closure; `fn mode_of(agents: &[GatewayAgent], name: &str) -> Option<&str>` replaces the two `find` chains. The order is: all six creations, then `pair`, then the wait, then the listing. The test must end under 70 lines (the developer reports the count).
- `gateway_filters_author_and_deduplicates_before_delivery_across_restart` (L195) splits into `gateway_ignores_an_unpaired_author_and_writes_no_state` (agent, pair, bind as in the base; the `someone-else` event gives `None` and the state file is absent), `gateway_delivers_a_replayed_event_once` (first and duplicate from `paired-owner`, one message to the target) and `gateway_remembers_delivered_events_across_a_restart` (its own first delivery, then a restarted `Gateway` over the same state file and the replayed event gives `None`, still one message). The base's check that the ignored id-1 event did not block the delivered id-1 event is covered by the first test's absent state file (declared).
- `gateway_maps_daemon_refusals_without_copying_daemon_text` (L406): four `say` calls on `Conversation`.
- `gateway_maps_rate_queue_and_exited_refusals` (L479) splits into `gateway_maps_the_rate_limit_refusal` (`human_inbound_per_minute: 1`), `gateway_maps_the_pending_queue_refusal` (`max_pending_per_recipient: 1`) and `gateway_maps_an_exited_recipient_refusal` (create, pair, `Kill`, then `say`; it keeps the session id `create_confined_with_team` returns). The base already started three daemons; the split adds none, and the dedup split adds two.
- The three outbound tests (L660, L726, L790) on `outbound_agent`, `send_to_human`, `expect_held` (give-up, unlisted) and `expect_undeliverable` (give-up, unlisted).
- The routes test (L294), the unbound/control test (L357, raw gate) and the bot test (L871) use `Stack`/`Conversation` where the pattern matches exactly, else stay as they are.

Behaviour preserved: every assertion and literal. Declared changes: the dedup and rate/queue/exited splits (2 extra daemons for dedup); the table loop and `NewSession::default()` in the agents test; `Stack::start` adds an admin connection and a fixture directory in the tests that move onto it and had none (none such: the three raw-gate tests above stay raw).

## 3. Out of scope

`src/gateway.rs`, `tests/common`, the Large Assertion Blocks (none in this file), Low Cohesion if it appears (dispositioned on merit).

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo test --test gateway -- --list`: 15 base tests; the dedup test and the rate/queue/exited test are replaced by three each: 15 - 2 + 6 = 19 tests.
- `cargo test --test gateway` passes; full `cargo test` once.
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j96 CAND` (remove the candidate output directory first): the four Large Methods and the three Code Duplication findings cleared; any added finding dispositioned on merit.
- Tester mutation check (scratch snapshot, AGENTS.md bounds; the daemon-backed tests are slow): `src/gateway.rs` author check, dedup file, refusal-line mapping, `NeedChannel` and give-up, and `src/daemon` remote eligibility; survivors rerun on the base file and the whole test binary.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 15 tests (13 tokio, 2 plain), 930 lines | `tests/gateway.rs` | probed `rg -c` by the consultant |
| `pair` must run after the team's agents exist (lease code refused for a team with no remote member; redeem snapshots members) | `src/daemon/remote.rs` L162-209, `tests/common/mod.rs` L216-235 | read by the consultant |
| `NeedChannel { id: String, agent: GatewayAgent }`; message ids are `String` | `src/gateway.rs` L45 | read by the consultant |
| outbound tests share agent creation, sender, `SendMessage` and `NeedChannel` | L660-L857 | read |
| `Stack` field order `fixture, admin, daemon, dir` drops the daemon before the state directory; `Daemon::shutdown(mut self)` consumes it | `src/daemon/lifecycle.rs` L164, L244 | read by the consultant |
