# Spec 3j99: gateway away-tag tests get a shared confined stack, send helpers and focused tests

## 0. Status

LOCKED. Context `a2amx-gateway-away-tags-tests-3j99-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `c79837f`.

Scope (may edit): `tests/gateway_away_tags.rs` only. Does not touch: any `src/` file, `tests/common/`, `tests/gateway.rs` and `tests/gateway_bots.rs` (their own `Stack` types stay file-local), `docs/` (the architect adds the review record and ledger rows).

## 1. Why

`tests/gateway_away_tags.rs` (361 lines, 4 `#[tokio::test]`) has one CodeScene finding (`target/scratch/base-3j98/findings.tsv`): Large Method at L17 (148 lines), the first test, which runs three scenarios against one daemon (away tags, attached means no tags, feature off). Causes, probed with `rg -c`:
- the gate `start_confined_daemon().await else { return }`, the admin connection, the fixture directory, `create_confined_with_token(.., Harness::Generic, None)` (5 calls), `gateway_client(..)` plus `issue_and_redeem(..)` (4), `Client::connect_addr(daemon.addrs()[0], token.trim())` (5) and `Gateway::new(dir.path().join("gateway-seen.json"), "UOWNER".into(), "CCTRL".into())` (5) are repeated in every test;
- the `SendMessage` to the human session with its `let Response::Accepted { id, .. } = .. else { panic!("expected Accepted") }` is spelled 6 times;
- the "fetch one outbound, assert it equals `Next::Send(..)`, then `outbound_done(.., true)`" block is spelled 5 times.

Alternatives rejected: moving the fixtures to `tests/common` (used by this file only); a table over the four tests (each has its own bots, tags and assertion shape); sharing `Stack` with the other gateway test files (each file keeps its own, as 3j97 and 3j98 decided).

## 2. Target shape (the consultant attacks this)

File-local items (field order matters for drop order):

- `struct Stack { fixture: TempDir, admin: Client, daemon: Daemon, dir: TempDir }` with `async fn start() -> Option<Stack>` (the gate, `Client::connect(dir.path())`, the agent directory), `async fn agent(&mut self, name: &str, mode: RemoteMode, team: &str) -> (String, Client)` (`create_confined_with_token(&mut self.admin, self.fixture.path(), name, Some(mode), Some(team_scope(team)), Harness::Generic, None)`, then `Client::connect_addr(self.daemon.addrs()[0], token.trim())`; returns the session id and the sender client; all agents of a stack share the one fixture directory), `async fn pair(&mut self, team: &str) -> Client` (`gateway_client(..)` then `issue_and_redeem`; runs after the team's agents exist), `fn gateway(&self) -> Gateway` (`Gateway::new(self.dir.path().join("gateway-seen.json"), "UOWNER".into(), "CCTRL".into()).unwrap()`; callers chain `with_allowed_bots` and `with_away_tags`) and `async fn shutdown(self)`.
- `async fn send_to_human(sender: &mut Client, to: &str, message: &str) -> String` (`SendMessage { to, subject: HUMAN_SUBJECT, message }`, returns the accepted id; `to` is `HUMAN_SESSION` or `"bot:majel"`).
- `async fn expect_sent(gateway: &mut Gateway, daemon: &mut Client, expected: &Outbound)` (asserts `gateway.outbound(daemon)` equals `Next::Send(expected.clone())`, then `outbound_done(daemon, &expected.id, true)`; the long-message test keeps its inline destructure, it asserts pieces rather than one `Outbound`).

- `struct AwayFixture { session: String, sender: Client, daemon: Client, gateway: Gateway }` and `async fn away_fixture(stack: &mut Stack) -> AwayFixture`: agent `gw-away-agent` Both in team `gw-away-team`, `stack.pair(..)` after the agent, the gateway `stack.gateway().with_allowed_bots([("majel", "UBOT1"), ("other", "UBOT2")]).with_away_tags(true, ["UBOT2", "UBOT1"])` with `CCHAN1` bound to `gw-away-agent@host-a`. Used by exactly the away and attached tests, so the split does not leave two copies of that setup (the 3j97 and 3j98 lesson). The other three tests keep their own bots and tags inline: those literals are what they pin.

Test layout (6 tests; base 4):

- `gateway_outbound_tags_owner_and_bots_in_order_while_away_and_empty_when_present_or_off` splits into three:
  - `gateway_outbound_tags_owner_then_away_bots_in_config_order_while_away` (`away_fixture`; the session is never attached; tags `["UOWNER", "UBOT2", "UBOT1"]`);
  - `gateway_outbound_has_no_tags_while_the_agent_is_attached` (`away_fixture`; the attach is made on a new `Client::connect(stack.dir.path())` (`Client::attach` takes `self`, so `stack.admin` cannot be used) with `Size { cols: 80, rows: 24 }` and `AttachMode::Plain` before the send, and `drop(attachment)` runs after the assertion and before `stack.shutdown()`, as in the base; tags empty);
  - `gateway_outbound_has_no_tags_when_the_feature_is_off` (agent `gw-off-agent` Both in team `gw-away-team` (the base literal), then `stack.pair("gw-away-team")` (without a lease the gateway sees no eligible recipient and the assertion fails); gateway `with_away_tags(false, ["UBOT1"])` (no allowed bots), bound `CCHAN2` only; message `feature off`; tags empty; `CCHAN2` is the expected channel).
- `gateway_outbound_send_only_sender_gets_owner_tag_and_no_bot_tag`, `gateway_outbound_bot_reply_gets_no_away_tags`, `gateway_outbound_long_owner_message_carries_away_tags_on_every_piece`: on `Stack` and the helpers; every name, mode, team, bot table, tag list, body and assertion stays.

Behaviour preserved: every assertion and literal of the four tests. Declared changes: the first test becomes three tests on three daemons (the base ran all three on one daemon, in order, the away step first; each new test is independent of the others); the feature-off test has one agent and one binding (the base also had the away agent and a `CCHAN1` binding that its assertion does not use) and its gateway uses the state file name `gateway-seen.json` (the base used `gateway-off-seen.json` because two gateways shared one directory); the present test has no preceding away message (the attach is still made before its send, as in the base).

## 3. Out of scope

`src/gateway.rs`, `tests/common`, `tests/gateway_bot_reply.rs` (its own Large Method, a later spec), the other `tests/gateway*.rs` files.

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo test --test gateway_away_tags -- --list`: 4 base tests, one replaced by three: 4 - 1 + 3 = 6 tests.
- `cargo test --test gateway_away_tags` passes; full `cargo test --no-fail-fast` once (a timing flake in `attach_cli` or `codescene_count` is rerun standalone and recorded).
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j98 CAND` (remove the candidate output directory first): the Large Method cleared; any added finding dispositioned on merit.
- Tester mutation check (scratch snapshot, AGENTS.md bounds): `src/gateway.rs` away-tag selection (`with_away_tags` enable flag, owner tag, bot tag order, bot-reply recipient exclusion, send-only sender), the per-piece tag copy and the attached-means-present decision in `src/daemon`; survivors rerun on the base file and the whole test binary. The developer reports the exact mutation diff of every survivor. Seams: `owner_cause(..).is_none()` at `src/daemon/admission.rs` L352, `Presence::cause` in `src/messaging.rs` (outside `src/daemon`) and `count_presence` in `src/daemon/attach.rs`; the grace period after a detach is not pinned by this file, before or after the split (the base's feature-off step used a different session), so a grace mutant is classified as a pre-existing gap, not a new survivor.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 4 tests, 361 lines; one finding Large Method L17 (148 lines) | `tests/gateway_away_tags.rs`, `target/scratch/base-3j98/findings.tsv` | probed |
| `start_confined_daemon()` 4, `daemon.shutdown` 4, `create_confined_with_token(` 5 calls, `gateway_client(` 4, `issue_and_redeem(` 4, `Client::connect_addr(` 5, `Gateway::new(` 5, `bind_channel(` 6, `outbound_done(` 5, `panic!("expected Accepted")` 6 | `tests/gateway_away_tags.rs` | probed `rg -c` |
| `Outbound { id, channel, pieces, tags }`, `Next::Send(Outbound)` | `src/gateway.rs` L34-46 | read |
| `pair` must follow the team's agents (a lease code for a team with no remote member is refused) | `src/daemon/remote.rs` L162-209 | read (3j97 and 3j98 consultants) |
| the base first test never attaches before the away step and drops the attachment after the present step | `tests/gateway_away_tags.rs` L69-127 | read |
| `owner_away` is computed when the gateway fetches the message, per sender session, and a plain attach counts presence before `attach` returns, so each new test is independent and the attach may precede the send | `src/daemon/admission.rs` L352, `src/daemon.rs` L160-174, `src/daemon/attach.rs` L426-427, `src/messaging.rs` L239-250 | read (consultant) |
| `Client::attach` takes `self` | `src/client.rs` L155-156 | read (consultant) |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: `tests/gateway_away_tags.rs` (361 to 322 lines; 4 tests to 6): CodeScene 463 to 465 (net +2). Cleared: the Large Method at L17. Added: three Code Duplication findings at L190, L220 and L253 (the feature-off, send-only and bot-reply tests).

Duplication disposition, on merit, recorded for the owner's review and not cleared: the three tests share the skeleton "one paired agent, one gateway, one bound channel, one send, one `expect_sent`", and differ in exactly what each pins (agent mode, allowed bots, away-tag configuration, recipient `HUMAN_SESSION` or `bot:majel`, channel, expected tags). The developer tried a five-argument `Stack::paired_agent` helper: it cleared one pair but added Excess Number of Function Arguments and String Heavy Function Arguments and lowered the file score (9.38 to 8.81), so it was reverted. A table over the three would hide each test's name and literals, the thing the tests pin. This is a change that trades a Large Method for three duplication findings; it is clearer to read (each test is 29 to 39 lines instead of one 148-line test) but the metric is worse, so it is flagged here for Zoli, not claimed as a CodeScene win.

Time: developer about 15 min; tester about 55 min (the first mutation run ran from the shared checkout's target directory and was discarded; the corrected run used an isolated scratch directory).

Mutants: developer 4 gateway mutants, all killed. Tester 9 mutants killed (enable flag, owner tag, bot-tag loop, bot-tag order, bot-reply recipient exclusion, `sender_receives`, tag vector in the outbound, `owner_cause(..).is_none()`, the presence count of a plain attach); no survivors. Architect mutant: `src/gateway.rs` L321 bot-tag extend removed, killed by the away and long-message tests, restored. Known gap, pre-existing and not pinned here: the grace period after a detach.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | MED: the present test needs a fresh `Client::connect` for the attach (`Client::attach` takes `self`) and an explicit drop before shutdown | stated in the spec (architect miss) |
| Draft review | consultant | MED: the feature-off test must pair after its agent (without a lease the gateway sees no eligible recipient) | stated in the spec (architect miss) |
| Draft review | consultant | MED: the away and attached tests would repeat a ten-line setup | `AwayFixture` added (architect miss) |
| Draft review | consultant | LOW: `expect_sent` takes `&Outbound`; the declared-change wording about the attach order was wrong; presence claims rows missing; the grace mutant needed classifying | all folded |
| Implementation | developer | after the split, three short tests still read as duplicates to CodeScene; the helper that removed one pair added argument findings | reverted to the spec shape, finding recorded above |
| Tester pass | tester | the first mutation run built from the shared checkout's target directory (a mutated scratch source was not compiled) | discarded, rerun from an isolated scratch directory; no survivor credited from the first run |

Change tags: `Stack`, `AwayFixture`, `send_to_human`, `expect_sent` and the split of the first test: engineering (each removes a setup repeated 4 to 6 times or gives a long test one behaviour). No cs-driven change; the three duplication findings are the cost of keeping one behaviour per test.
