# Spec 3j144: the presence fixture moves to `tests/common` as `RemoteFixture`, and the 164-line human-outbound test becomes three tests over it

## 0. Status

LOCKED. Context `a2amx-remote-fixture-3j144-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `d832c5d`. Scan baseline: `target/scratch/cand-3j143` (311 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/common/remote_fixture.rs` (new), `tests/common/mod.rs` (one `pub mod` line), `tests/presence/main.rs`, `tests/presence/owner_presence.rs`, `tests/presence/remote_status.rs`, `tests/presence/away_notice.rs` (the rename `PresenceFixture` to `RemoteFixture` and the imports only), `tests/human_inbound/main.rs` (imports), `tests/human_inbound/outbound.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), the other `tests/presence` files (`presence_clock.rs`, `viewers.rs`: they do not name the fixture), the other `tests/human_inbound` files.

Public test seams, unchanged: the confined daemon over `Client` (`NewSession`, `SendMessage` to `human:owner`, `HumanOutboundNext/Done`, `MessageStatus`, `ListMessages`, lease codes). Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j143/findings.tsv`, `tests/human_inbound/outbound.rs:4`: Large Method (164 lines) and Complex Method (cc 10). That one test runs four behaviors on one daemon (an agent-to-agent message is not claimable by the gateway; a human send is fetched, marked sent and then `submitted`; a second `Done` is an unknown message; a failed report makes the message `undeliverable`), and three sibling tests in the same file (`send_to_human_send_mode_needs_a_lease_and_exact_address`, `human_outbound_rechecks_sender_eligibility_before_gateway_fetch`, `outbound_respects_the_human_pending_queue_limit`) repeat the same twenty setup lines: confined daemon, admin client, temp directory, `create_confined_with_token` with a team scope, the sender's token client, `gateway(..)`, `issue_and_redeem`.

`tests/presence/main.rs` already has exactly that setup as `PresenceFixture` (`start(limits, scope)`, `sender(name, mode)`, `pair()`, `attach`, `exited_session`, `shutdown`), plus `send_to_owner`, `accepted_id` and `take_outbound`, which the spec 3j142 note said to lift to `tests/common` if `human_inbound` adopted them. Both directories now use them, so they move:

**`tests/common/remote_fixture.rs` (new).** `pub struct RemoteFixture { pub sender_dirs: Vec<TempDir>, pub admin: Client, pub daemon: Daemon, pub dir: TempDir, pub scope: String }` with `pub async fn start(limits: Limits, scope: &str) -> Option<Self>`, `sender`, `pair` and `shutdown`, bodies unchanged, and `pub async fn send_to_owner`, `pub fn accepted_id`, `pub async fn take_outbound`, moved as written. `common/mod.rs` gains `pub mod remote_fixture;`. `attach` and `exited_session` stay in `tests/presence/main.rs` as an `impl RemoteFixture { .. }` block (inherent impls may sit anywhere in the crate; both methods are presence-only and `attach` names `Size` and `AttachMode`). `tests/presence/*` rename `PresenceFixture` to `RemoteFixture` (24 mentions in four files, struct and impl lines included) and `tests/presence/main.rs` imports the moved items from `common::remote_fixture` and drops `use a2amx::daemon::Daemon` and `use tempfile::TempDir`, which only the moved struct used (under `-D warnings` they would fail clippy), so the presence submodules keep reaching them through `use super::*`. Nothing else in presence changes.

**`tests/human_inbound/outbound.rs`.** `main.rs` imports `RemoteFixture`, `accepted_id`, `take_outbound` from `common::remote_fixture` (unused-import warnings are the check that nothing is imported without a caller). The 164-line test becomes three, each on its own `RemoteFixture::start(Limits::default(), "outbound-team")` (the old scope), sender `outbound-agent` in `RemoteMode::Send`, in this order: `start`, `fx.sender(..)`, `fx.pair()` (the lease snapshots its members when the gateway redeems the code, `src/daemon/remote.rs:194-204`, so the sender must exist before `pair()`; test 1's `agent-target` is created after `pair()`, as in the old test). Bind the gateway that `pair()` returns in every test that pairs:

1. `an_agent_to_agent_message_is_not_claimable_by_the_gateway`: a target session `agent-target` in the same team scope (`create_confined_with_team`, as the old test), the sender sends it `Agent-only`/`The gateway must not claim this.`; `HumanOutboundDone { id, sent: true }` from the gateway answers `Error { message: "unknown message" }`; `MessageStatus` of that id is `pending`; and `HumanOutboundNext` answers `HumanOutbound { message: None }`. (The last step is new but pins what the old test showed implicitly: the old step 2 fetched the human message while the agent message sat pending, so `Next` never handed the gateway an agent-to-agent message.) The agent send's id comes from `accepted_id`.
2. `a_human_send_is_fetched_by_the_gateway_and_then_reported_submitted`: send to `HUMAN_SESSION` with subject `Need help` and body `Please check the latest result.`; the `Accepted` carries `recipient_hold: None, recipient_quota: None, owner_present: None` (the old match, kept inline, not `accepted_id`: it checks three more fields); the send itself uses `send_to_owner`; `take_outbound` of the whole `HumanOutboundMessage` (`from: "outbound-agent@host-a"`, `to: "human:owner"`, `owner_away: true`, `sender_receives: false`); `MessageStatus` is `submitted`; a second `Done` for the same id answers `unknown message`.
3. `a_gateway_failure_report_marks_the_message_undeliverable`: `send_to_owner` of `Another request`/`This one should report failure.` with `accepted_id`; `HumanOutboundNext` returns a message with that id; `Done { sent: false }` answers `Ok`; `MessageStatus` is `undeliverable` with detail `the gateway could not send it`.

The old test's step 3 ran after step 2 on the same daemon, and its FIFO position behind step 2 was never asserted (step 2 completed with `Done` before step 3 sent), so the split loses no pinned behavior. `take_outbound` is stricter than the old step 2 in one way: it asserts `Ok` for `Done { sent: true }`; the old test asserted it too (`assert_eq!(.., Response::Ok)`), so it is equal.

Helper callers: `accepted_id` in test 1 (the agent send), test 3 and the eligibility test (the three places that matched `Accepted { id, .. } => id`); `send_to_owner` (imported into `human_inbound/main.rs` with the others) wherever a test sends to `HUMAN_SESSION` and keeps the response (tests 2 and 3, the eligibility, lease and queue tests), so the seven-line `SendMessage` block is not repeated six times in the file. `take_outbound` has one caller (test 2) here and six in presence.

The three sibling tests adopt the fixture (`start` with their own limits and scope names, `sender`, `pair`; `human_outbound_rechecks_sender_eligibility_before_gateway_fetch` keeps `limits_with(1, 10)` and its 1.1 s sleep; the queue-limit test keeps `max_pending_per_recipient: 1`); where the sender's token client and the response are only asserted `Accepted`, `accepted_id` is not used (they match `Accepted { .. }` without needing the id). Their sender names and scope names stay as they are, so the failure texts and the lease flows are unchanged. The two refusal tests (`send_to_human_requires_enablement_and_stores_nothing_when_refused`, `send_to_human_without_a_team_is_refused_for_send_and_both_modes`) stay as they are: they create senders with no team scope or no mode, which `RemoteFixture::sender` does not offer.

Tag: `engineering` (one fixture serves two directories instead of two copies of the same setup; a four-behavior test becomes three named tests).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Row `outbound.rs:4` Large Method 164, Complex Method cc 10 | `findings.tsv` | probed |
| `PresenceFixture` has 24 mentions: `main.rs` 2, `remote_status.rs` 3, `owner_presence.rs` 13, `away_notice.rs` 6 (line counts) | `rg -c PresenceFixture tests/presence` | probed |
| Presence submodules reach the moved items through `use super::*` from `main.rs` | `tests/presence/*.rs` begin with `use super::*;` | read |
| Inherent `impl` blocks outside the defining module are allowed in one crate; each test binary compiles `common` as a module of that crate | `#[path = "../common/mod.rs"] mod common;` in each binary | read |
| `tests/common/mod.rs` carries `#![allow(dead_code)]`, so a fixture unused by a binary is not a warning | `tests/common/mod.rs:4` | read |
| `take_outbound` and `accepted_id` do the old test's step 2 assertions (`Next` equal, `Done { sent: true }` is `Ok`) | `tests/presence/main.rs:113-152`, `outbound.rs:96-123` | read |
| `send_to_owner`, `accepted_id`, `take_outbound` are used only by presence today; `tests/broker/reset_stale_draft.rs:23` has its own private `accepted_id` (no clash, a later adoption candidate) | `rg -n` over `tests/` | probed by the consultant |
| The lease snapshots its members at redeem, so a sender created after `pair()` is not a member | `src/daemon/remote.rs:194-204` | read by the consultant |
| `tests/human_inbound` has 17 rows in `findings.tsv`, two of them in `outbound.rs` (`:4`); only those are in scope | `findings.tsv` | probed |

## 3. Out of scope

- The other seven `tests/human_inbound` files and their rows (a later spec can adopt `RemoteFixture` there), `presence_clock.rs`, `viewers.rs`, `src/`.
- Changing any assertion text or limit.

## 4. Acceptance

- `cargo test --test human_inbound -- --list`: 51 before, 53 after (the 164-line test becomes three; the count includes the one `fake_discord` test compiled into every binary); `cargo test --test presence -- --list`: 32 before and after.
- `cargo test --test presence` and `cargo test --test human_inbound`: all pass, twice in a row.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppressions; `rg PresenceFixture tests` finds nothing.
- The architect's whole-tree scan: `outbound.rs:4` Large Method and Complex Method gone; no row added anywhere (the moved fixture adds no `common` row).
- Mutation pass (tester, scratch snapshot): in the three new tests each expected text and field changed (killed); `RemoteFixture::sender` mode or scope swapped (killed by the tests that depend on them); `pair` skipped in tests 2 and 3 (killed: the send is refused); the `owner_away` expected value flipped (killed); in the product code, `src/daemon/admission.rs` `HumanOutboundDone` accepting an agent-to-agent message id and `HumanOutboundNext` returning a pending agent-to-agent message (both killed by test 1), and the failed-report detail text changed (killed by test 3); `take_outbound`'s `Done` removed (unobservable per the 3j142 ledger classification, or killed by the second-`Done` assertion in test 2: classify what is observed).
- Developer evidence: formatted non-blank line counts of the three new tests and of each sibling test, before and after, and the two `--list` counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The draft said the sender is created "after `fx.pair()`"; the lease snapshots its members at redeem (`src/daemon/remote.rs:194-204`), so that order refuses the human send | Spec states the order `start`, `sender`, `pair` (agent-target after `pair`); the tester's "sender created after pair" mutant is killed |
| Draft review | consultant | The split lost an implicit pin: the old step 2 fetched the human message while the agent message sat pending, so `Next` never handed the gateway an agent-to-agent message | Test 1 asserts `HumanOutboundNext` answers `message: None` after the agent send |
| Draft review | consultant | `--list` acceptance said "one more test" (it is two: 51 to 53); `Daemon` and `TempDir` imports would become unused in `presence/main.rs`; `accepted_id` and `send_to_owner` callers were not named | Spec corrected on all three |
| Tester pass | tester (gpt-5.6-luna) | The "Next returns a pending agent message" product mutant was invalid (the recipient literal is an address, the query filters by session id) and is not credited | Classified no seam below; ledger row added |

Times: not measured for this spec.

Mutants (tester, 28 unique, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, both checksums unchanged): 24 killed, 3 survivors, 1 invalid. Survivors: agent-only subject and body changed (unobservable: test 1 pins non-claimability and status, not the text); `accepted_id` accepting a `Failed` response (unobservable: every caller receives `Accepted`). Invalid: `HumanOutboundNext` returning a pending agent-to-agent message (no seam: it needs a store-query change that also breaks agent delivery; the new `message: None` assertion still pins the behavior through the real queue). Product-side kills: `HumanOutboundDone` accepting an unknown attempt (test 1), failed-report detail (test 3), lease redeem omitting the sender (tests 2 and 3). `RemoteFixture::sender` mode Send to Both is killed only by the presence send-only test, not by tests that already use Both.

CodeScene: 311 to 309; Complex Method and Large Method on `tests/human_inbound/outbound.rs:4` cleared, none added. `engineering`: one fixture serves two directories instead of two copies of the same setup, and a four-behavior test becomes three named tests (50, 47 and 41 non-blank lines); the three sibling tests shrank (61 to 32, 59 to 42, 48 to 23). Design read: `RemoteFixture` fields are `pub` because both directories read them; no pass-through helper added.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
