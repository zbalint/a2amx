# Spec 3j87: relay outbound and reconnect tests, shared fixtures and one claim per test

## 0. Status

LOCKED. Context `a2amx-relay-outbound-tests-3j87-2026-12-16`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `ea4832e`.

Scope (may edit): `tests/relay/outbound_and_reconnect.rs`, `tests/relay/main.rs` (two new fixtures, section 2.1). Does not touch: any `src/` file, the other `tests/relay/*.rs` modules (a follow-up may adopt the new fixtures there), `tests/common/`, `docs/` other than this spec's review record.

Public seams: the real relay (`a2amx::relay::run`) over `FakeDiscord`, a real daemon, the `a2amx gateway run` binary. No production change.

## 1. Why

CodeScene reports 9 findings on `tests/relay/outbound_and_reconnect.rs` (690 lines, six tests): Large Method on all six (LoC 100, 93, 80, 72, 83, 221), Complex Method on two (cc 9 and 16), Low Cohesion. The cause is repeated setup text, not many behaviors: five tests write the same two files (`config/gateway.toml`, `state/gateway/pairing.json`) and spawn the relay inline, nine places spell the same 6-line "find the channel named X" lookup, three tests spell the same send-and-read-the-id match and three the same status polling loop; one test (`relay_end_to_end_confined_both_and_send_agents`) holds three separate claims (inbound to a paired agent, a long outbound split, a send-only agent refusing inbound) in 221 lines.

Lesson applied from 3j86: the Sonar gate fails on repeated same-shape literals, and rustfmt gives a long call one argument per line, so a fixture must remove the repeated text, not just move it.

Alternatives rejected:
- Folding the six tests into one table-driven test: the claims differ (stop paths, timing, a binary seam).
- A harness type for all six tests: only the end-to-end claims share a long setup; the other five need small functions.
- Splitting the end-to-end test into single-agent runs: loses the two-bound-channels routing pin (consultant finding); every split test keeps all three agents.
- Replacing the sibling modules' copies of the channel lookup in the same spec: separate files, separate review (follow-up, section 5).

## 2. Target shape

### 2.1 Fixtures in `tests/relay/main.rs`

- `async fn channel_named(discord: &FakeDiscord, name: &str) -> String`: `eventually` over `discord.channels()`, first entry with kind 0 and that name, returns its id. It replaces the 9 identical `find(|(_, kind, name, _)| *kind == 0 && name == ..)` blocks of the base (control at L49, L139, L238, L329, L425, L535; `fail-agent` L58, `both-agent` L552, `send-agent` L560). The in-test loop at L420-432 is replaced too (2.3 item 3).
- `fn write_paired_gateway(home: &Path, config_toml: &str)`: `valid_gateway(home)`, then `write_file` of `config/gateway.toml` with `config_toml` and of `state/gateway/pairing.json` with `{"guild_id":"123","user_id":"456"}`, both 0o600. Callers: the five tests with this text and the trace test (which then calls `relay_files::write_token(.., "fake-token")` as the base; the base order of the independent files differs, the end state is the same). The toml strings stay at the call sites.

### 2.2 Fixtures in `outbound_and_reconnect.rs`

- `async fn confined_agent(admin: &mut Client, name: &str, team: &str, mode: RemoteMode) -> (TempDir, String, String)`: makes the fixture `tempdir()` and calls `common::create_confined_with_token(admin, dir.path(), name, Some(mode), Some(common::team_scope(team)), Harness::Generic, Some(Deliver::Hold))`; returns `(dir, session, token)`. 4 callers (the two `failed_*` tests and `ConfinedRelay::start` twice). The returned `TempDir` must outlive the session (it is the confined session's working directory).
- `async fn send_to_owner(client: &mut Client, subject: &str, message: &str) -> String`: `SendMessage` to `human:owner`, the `Accepted { id, .. }` match with the `unexpected send response` panic. 3 callers.
- `async fn wait_for_message_state(client: &mut Client, id: &str, state: &str, detail: Option<&str>)`: the 10 s `timeout` loop over `MessageStatus` until `message.state == state` and, for `Some(text)`, `message.detail.as_deref() == Some(text)`; `None` means the detail is not checked. 3 callers (`undeliverable` with the detail twice, `submitted` with `None`).
- `async fn list_messages(admin: &mut Client, session: &str) -> Vec<MessageInfo>`: `ListMessages { session: Some(..), state: None }` and the `Response::Messages` match with its panic. 3 callers in the inbound test (the count before, the polling loop, the count after; the counts use `.len()`). `MessageInfo` is `a2amx::wire::MessageInfo` (`src/wire.rs` L597).
- The two tests that stop the relay with `stop: pending` and `task.abort()` start through `spawn_relay(home, &discord)` and bind the sender as `_stop`, never `_`: `spawn_relay`'s stop future completes when the sender drops (`main.rs` L99-101), so a `_` pattern drops it at once and the relay exits. Behavior is unchanged: the relay is stopped by `abort`.

### 2.3 Tests (assertions copied verbatim; only the adaptations named here)

1. `failed_outbound_post_reports_undeliverable`, `failed_channel_creation_reports_undeliverable`, `daemon_down_answers_only_the_paired_author_and_reconnects_after_restart`, `reconnect_waits_for_configured_interval`: same bodies over the fixtures; each under 70 lines. The daemon-down test keeps its FIFO sentinel comments and retry loop; the reconnect test keeps its listener task.
2. `relay_end_to_end_confined_both_and_send_agents` becomes three tests that each start the same relay with all three agents (the base proves routing with two bound channels: `Gateway::channel_for`, `src/gateway.rs` L124, searches every bound channel, so a one-agent relay would let a first-match mutant pass). Fixture `ConfinedRelay` (state that travels together):
   - fields: `home: TempDir`, `daemon: Daemon`, `discord: FakeDiscord`, `admin: Client`, `gateway: Client` (held for the daemon's lease view, dropped in `finish`), `control: String`, `stop: oneshot::Sender<()>`, `task: JoinHandle<anyhow::Result<()>>`, `both: RelayAgent`, `send: RelayAgent`, `_fixtures: Vec<TempDir>` (the three sessions' working directories); `struct RelayAgent { session: String, token: String, channel: String }`.
   - `async fn start() -> Option<Self>`: returns `None` when `common::start_confined_daemon()` does (the base's early return), then the base order verbatim: `FakeDiscord::new("123", 2)`; admin client; `confined_agent` for `both-agent` (team `both-team`, `Both`) and `send-agent` (team `send-team`, `Send`); the base's `common::create_confined_with_team(.., "unleased-agent", Some(Both), Some(team_scope("unleased-team")))` call unchanged, which has no token and no lease; `common::gateway`; `issue_code` for `both-team` and `send-team`; `write_paired_gateway` with the base toml (`sync`, `idle` 10ms, `member_check` 20ms, no reconnect); `spawn_relay`; `channel_named` for control; the two code pushes from `456`; wait for `posts(control).len() >= 2`; `channel_named` for both agent channels. The base's `discord_config.token = loaded.token.clone()` is dropped: probed (section 7) that the test passes without it.
   - `async fn finish(self)`: stop sent, `settled(task)` is_ok, gateway dropped, `daemon.shutdown()` (the base tail).
   - Tests: `paired_agent_receives_only_the_paired_users_channel_messages` (the `ignored other` and `inbound to both` pushes, the pending/`to`/count assertions); `long_outbound_is_split_under_the_post_limit_and_submitted` (the 4500-character message from the send agent, the posts check, the `submitted` wait); `send_only_channel_refuses_inbound_and_unpaired_agent_gets_no_channel` (the `cannot send` push and reply assertion, and the `!any(name == "unleased-agent")` assertion, evaluated after `start` has resolved both channels as in the base). Cost: two more relay starts (about 2 s each).
3. `gateway_run_with_trace_logs_leak_no_token`: the spawned `gateway run` child is held in a kill-on-drop guard `struct GatewayChild(Option<std::process::Child>)` (`Drop` kills and waits; `finish(self) -> Output` takes the child and uses `kill_and_wait`), so any panic, including the later `eventually` timeout, stops the child. The control wait becomes `channel_named`. This replaces the base's hand-written timeout match, whose only extra is two `eprintln!` lines of the child's output on that one timeout: that diagnostic is lost, named here as the one behavior change; the leak fix is `engineering`. `write_paired_gateway` with the base toml text (`api_base`, `gateway_url`), then `write_token("fake-token")`. Expected about 60 lines.

`use a2amx::discord::Discord;` (L1) is removed if no `Discord::new` remains in the file (an unused import fails `-D warnings`).

## 3. CodeScene admission (expected; confirmed with `scripts/codescene-count.sh`)

Expected to clear: all 9 findings (hand counts: inbound test about 65 lines, long-outbound about 30, send-only about 25, trace about 60, `ConfinedRelay::start` about 65 once `spawn_relay` and `confined_agent` carry the spawn and the 9-line agent calls). If `start` or the inbound test stays over 70 lines the developer reports the count and the architect decides; no wrapper is added to clear a finding. The Sonar duplication gate is judged by the gate run: the repeated 10-line agent-creation blocks and the three identical `ListMessages` matches are removed by `confined_agent` and `list_messages`.

## 4. Decided after review

- `ConfinedRelay::start()` takes no parameters: every split test runs the base's three agents, so no routing pin is lost.
- No shared `gateway run` launcher: the other spawn (`startup_failures.rs` L331) differs in arguments and stdout handling; the guard type has one caller here, a second in `startup_failures.rs` is a follow-up.

## 5. Out of scope

Adopting `channel_named` and `write_paired_gateway` in `pairing.rs` (10 lookups), `sync_and_members.rs` (4), `startup_failures.rs`, `pairing_guards.rs`; any `src/` change; changing sleeps, timeouts or the FakeDiscord.

## 6. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test relay`: 85 listed now; after the split 87 listed (3 tests replace 1; the 85 includes `common::fake_discord::tests::push_message_survives_gateway_reconnect`); all pass.
- `cs check` on each edited file; staged `scripts/codescene-count.sh compare target/scratch/base-3j86 CAND` shows the 9 findings cleared and no new finding, or each remaining one named.
- Full `cargo test` once; mutation check (developer 4 mutants, tester 14+) in `src/relay.rs` and `src/gateway.rs`: the undeliverable detail text, the post length limit, `allowed_mentions`, the reconnect interval, the paired-author filter, the unreachable line, the send-only refusal text, the `submitted` state, and `Gateway::channel_for` returning the first bound channel instead of the target (src/gateway.rs L124); each mutant names the failing new test.

## 7. Claims (verified before locking)

| claim | where | how |
| --- | --- | --- |
| 6 tests, 20 lines containing `assert`, 690 lines; 85 listed, 87 after | `tests/relay/outbound_and_reconnect.rs`, `cargo test --test relay -- --list` | probed |
| `spawn_relay` builds `Discord::new(discord.discord_config())`, a stop oneshot that completes when the sender drops, `pair: None` | `tests/relay/main.rs` L86-109 | read |
| The end-to-end test passes without `discord_config.token = loaded.token.clone()` (`fake-token` is accepted; no token check in the fake) | base L518-519; probe: line removed, `cargo test --test relay relay_end_to_end` 1 passed, file restored by checksum | probed |
| 9 channel lookups of the same shape (control L49, L139, L238, L329, L425, L535; agents L58, L552, L560) | base | read (`rg`) |
| teams are `both-team`, `send-team`, `unleased-team`; the unleased agent uses `common::create_confined_with_team` (no harness, no token) | base L476-502, `tests/common/mod.rs` L76 | read |
| each confined session runs in its fixture directory (`sleep 30`), so the `TempDir`s must outlive it | `tests/common/mod.rs` L87 | read |
| `Gateway::channel_for` searches all bound channels | `src/gateway.rs` L124 | read (consultant) |
| a second `gateway run` spawn exists with other arguments | `tests/relay/startup_failures.rs` L331 | `rg` |
| `Response::Accepted { id, .. }`, `Response::Status { message: MessageInfo }` (`state`, `detail: Option<String>`), `Client::request(&mut self, Request) -> anyhow::Result<Response>` | `src/wire.rs` L355, L379, L597; `src/client.rs` L129 | read (consultant) |
| older specs cite line anchors of this file | `docs/specs/spec-3iu`, `3j58`, `3iw`, `3ey` | historical, not edited |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/relay/outbound_and_reconnect.rs` (690 lines, 9 findings) became 549 lines with 8 tests (5 kept, the end-to-end test split in 3) and 6 fixtures; `tests/relay/main.rs` +22 lines (`channel_named`, `write_paired_gateway`). 85 listed tests became 87. CodeScene 541 to 533: Complex Method 2, Large Method 6 and Low Cohesion 1 cleared; one `String Heavy Function Arguments` added at file level (score 9.68). Longest test 64 lines, `ConfinedRelay::start` 59. Full suite 2180 passed, 0 failed, 3 ignored.

Time: developer about 25 min; tester about 55 min (15 mutants, the channel-order runs 5 times each for two variants, a HEAD baseline build).

Mutants: tester 15 credited kills plus the channel-order runs; developer 4 killed; architect 2 (`MAX_CHAT_CHARS` 2001 killed, 1999 survived, see below). Disposition of survivors: tester's own gateway-client-drop mutant is equivalent (redundant setup); the `Gateway::channel_for` mutants depend on `HashMap` order (first-key variant: long-outbound test 5/5, other tests 0/5; last-key variant: long-outbound 2/5): unobservable by a single deterministic run, as in the base (the base had the same single multi-channel test); `MAX_CHAT_CHARS` 1999 is a gap in committed code (every test uses the constant or `<= 2000`; base too), recorded in `docs/verification-debt.md`; it is on a message-delivery path, so it needs the owner's approval to stay open.

CodeScene finding left, for the owner's review: `String Heavy Function Arguments` on the fixtures `confined_agent` (name, team), `send_to_owner` (subject, message), `wait_for_message_state` (id, state, detail) and `list_messages` (session). Each string is a value the protocol types as `String` (`Request::MessageStatus { id }`, `MessageInfo.state`, session and team names, subject and body). A scratch probe replacing `wait_for_message_state` by a predicate parameter left the finding in place (9.68), so no single fixture drives it. Clearing it would need newtypes or a parameter object for agent name and team, or subject and body; a senior would not write that. Tagged `engineering` for the fixtures (they remove nine copied blocks), no `cs-driven` change.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the split into single-agent runs drops the two-bound-channels routing pin (`Gateway::channel_for`) | every split test starts the same three agents (architect miss) |
| Draft review | consultant | spec said teams `<name>-team` and one create helper; the base uses `both-team`, `send-team`, `unleased-team` and `create_confined_with_team` for the unleased agent | corrected in the lock (architect miss) |
| Draft review | consultant | `ConfinedRelay` omitted the session `TempDir`s; lookup count was 6 not 9; `start()` hand count about 20 lines low | fields, counts and `confined_agent`, `list_messages`, `spawn_relay` reuse added (architect miss) |
| Draft review | consultant | the trace test leaks the `gateway run` child on a late timeout | `GatewayChild` kill-on-drop guard; the child-output `eprintln!` on the early timeout is lost, named in the spec |
| Draft review | consultant | `_` instead of `_stop` would drop the stop sender and end the relay at once | spec binds `_stop` |
| Draft probe | architect | the base's `discord_config.token` replacement is inert (test passes without it) | dropped and recorded as a claim |
| Tester pass | tester | first mutation runner used `--exact`, ran 0 tests | discarded, rerun; not counted |
| Architect review | architect | `MAX_CHAT_CHARS` 1999 survives (base too) | ledger row, owner decides |
