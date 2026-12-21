# Spec 3j146: the inbound-admission tests adopt `RemoteFixture` and the `human_inbound` helpers

## 0. Status

LOCKED. Context `a2amx-inbound-admission-3j146-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a2098d8`. Scan baseline: `target/scratch/cand-3j145` (306 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/human_inbound/inbound_admission.rs`, and in `tests/human_inbound/main.rs` only the removal of `TeamScope` from the `a2amx::messaging` import (its single user is the inline literal in the first test, which becomes `team_scope(..)`; left in place it is an unused import and clippy `-D warnings` fails). Does not touch: `tests/common`, the rest of `main.rs` (the helpers `human_inbound`, `assert_refused`, `message_count` and the fixture method `target` exist since spec 3j145), the other `human_inbound` files, `src/`, `docs/`.

Public test seams, unchanged: the confined daemon over `Client` (`HumanInbound`, `ListMessages`, `Kill`, `Explain`, `IssueLeaseCode`, `RedeemLeaseCode`). Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j145/findings.tsv`, `tests/human_inbound/inbound_admission.rs`: `:1` Low Cohesion, `:319` Large Method (77 lines, `lease_membership_is_fixed_and_survivors_keep_access_after_partial_down`), `:458` Large Method (76, `inbound_requires_a_running_confined_recipient`). Most of its twelve tests repeat the setup that spec 3j145 gave names to (`start_confined_daemon`, an admin client, a temp dir, `create_confined_with_team`, a gateway, usually `issue_and_redeem`), the 11-line `Request::HumanInbound` request (12 occurrences), the `ListMessages` unwrap, and the `failed_code` plus `failed_message` pair.

Target shape, no new helper and no new fixture method (everything exists):
- Every `Request::HumanInbound { .. }` request becomes `human_inbound(&mut gateway, to, body).await`.
- `ListMessages { session: None, state: None }` sites: `:37` (`assert!(messages.is_empty())`) becomes `assert_eq!(message_count(&mut admin).await, 0)` and `:154` (`len() == 1`) becomes `assert_eq!(message_count(..).await, 1)`; `:201` (the `:168` test reads id, state and detail in a loop) and `:433` (`gateway_inbound_is_stored..` reads message fields) keep their unwrap.
- The one `failed_code(response.clone())` plus `failed_message(response)` pair (`:31-35`) becomes `assert_refused(..)`; assertions on the code or the message alone stay.
- Fixture adoption, by test (line numbers are the current ones):
  - Adopt `RemoteFixture::start(limits, scope)`, `fx.target(name, mode)` per target and `fx.pair()`: `:115` (limits `limits_with(1, 10)`), `:319` (`Limits::default()`; four targets, `joined-member` and `restarted-member` still created after the lease), `:398` (keeps its `drop(gateway)` before `fx.shutdown()` and its own `ListMessages` unwrap).
  - Adopt `start` and `target` with the gateway taken from the free functions on the fixture's fields (`gateway(fx.dir.path(), fx.daemon.addrs()[0])`, `issue_code(&mut fx.admin, ..)`, `issue_and_redeem(&mut fx.admin, &mut gateway, &fx.scope)`): `:4` (inline `TeamScope` becomes the scope name `"lease-team"`), `:64` (its `IssueLeaseCode` before the target is unchanged), `:230`, `:273`.
  - Keep their setup: `:168` (`create_confined_with_token` with `Deliver::Auto`; the fixture's `sender` hard-codes `Hold`), `:458` and `:537` (`create_confined` with no team, `new_agent`, `new_session_request`), `:561` and `:616` (two team scopes).
- `lease_membership_is_fixed_and_survivors_keep_access_after_partial_down` keeps the local `kill` helper.
- `inbound_requires_a_running_confined_recipient` keeps its three different recipients and the exited-session wait loop; its three `failed_code` blocks collapse to `failed_code(human_inbound(&mut gateway, to, "message").await)`.

Tag: `engineering`. `:1` Low Cohesion will remain (twelve tests that share no state and a single-caller `kill`); the architect records a false-positive candidate row. A real subject split exists (`:64`, `:230`, `:273`, `:561` and `:616` test lease-code issue and redeem, not inbound admission) and is a later spec, not part of this one.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `:1` Low Cohesion, `:319` 77, `:458` 76 | `findings.tsv` | probed |
| 12 `Request::HumanInbound` occurrences, 12 tests in the file | `rg -c` | probed |
| The helpers `human_inbound`, `assert_refused`, `message_count` and `RemoteFixture::target` exist and are reachable by `use super::*` | `tests/human_inbound/main.rs`, `tests/common/remote_fixture.rs` | read (3j145) |
| `TeamScope` has one user in the whole `human_inbound` crate (`inbound_admission.rs:15`); `common/mod.rs:210-217` `team_scope` builds the same fields | `rg -w TeamScope tests/human_inbound` | probed by the consultant |
| `fx.target` uses one temp dir per target; the shared cwd of the old tests does not matter (`remote_ineligible` reads no cwd; `rate_limits.rs` already does this) | `src/daemon/remote.rs:257-298` | read by the consultant |
| `RemoteFixture::sender` hard-codes `Deliver::Hold` | `tests/common/remote_fixture.rs:116` | read |
| Targets created after the lease do not join it (the lease snapshots members at redeem) | `src/daemon/remote.rs:194-204`; the test's own assertions | read |

## 3. Out of scope

Other files; new helpers; changing any limit, scope, name, text or code.

## 4. Acceptance

- `cargo test --test human_inbound -- --list | tail -1`: 53 before and after; `cargo test --test human_inbound` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppressions.
- Whole-tree scan: `:319` and `:458` gone; no row added anywhere.
- Mutation pass (tester, scratch snapshot, classify every survivor; do not expect all killed): each asserted code and text in the file changed by one; `limits_with` arguments: `:66` code_secs 17 (killed: `valid_secs` is asserted), `:116` lease 1 to 2 (killed), `:231` code 1 to 2 (killed); `:66` lease_secs, `:116` and `:169` code_secs and `:231` lease_secs are expected equivalent or unobservable, `:169` lease 1 to 2 depends on delivery timing (classify); `fx.target` mode Both to Send in the lease-membership test: `second-member`, `joined-member`, `restarted-member` killed, `first-member` expected unobservable; the `joined-member` created before `pair` (killed: it would be a lease member); product side in `src/daemon`: lease membership recomputed after redeem (killed by the membership test), an exited recipient accepted (killed). The unconfined-recipient check removed at `src/daemon/remote.rs:266` is expected equivalent (the next check returns the same code and no wire path creates an unconfined remote session): classify it, do not expect a kill.
- Developer evidence: formatted non-blank line counts of every test before and after, the list of tests that adopted the fixture and those that did not.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | Clippy blocker outside the draft's scope: `TeamScope` has one user in the whole crate (the first test's inline literal), so adopting `team_scope(..)` leaves it unused in `main.rs` | Scope extended to that one import line |
| Draft review | consultant | The draft said "the file repeats the setup in twelve tests" and its adoption rule ("exactly X") was ambiguous for four tests; the spec text claimed more pairs and listing sites than exist; several `limits_with` and the unconfined-recipient product mutant were mispredicted (equivalent, not killed) | Spec lists the tests by name (adopt, adopt with free functions, keep), the exact sites, and a mutation list that asks for classification |
| Tester pass | tester (gpt-5.6-luna) | One mutant (joined-member before pair) first ran from the main checkout instead of the scratch snapshot; discarded, rerun in scratch and killed; the end checksum matched the start | Disclosed; no source change resulted |

Times: not measured for this spec.

Mutants (tester, 40, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, checksum unchanged): 32 killed, 8 survivors. All 21 assertion mutants killed; membership mutants (second, joined and restarted mode, joined and restarted created before the lease) killed; product side: stored lease-member check disabled and the exited-recipient guard removed killed. Survivors: lease and code durations that no test asserts (send-team lease, expiry and queued code, the code-team lease), the queued-eligibility lease 1 to 2 (timing-dependent: unobservable), `first-member` mode Both to Send (killed before any inbound: unobservable), the local `kill` helper's `now: false` (unobservable), and the unconfined-recipient guard removed at `src/daemon/remote.rs:266` (equivalent: the next check returns the same code). No no-seam or gap survivor.

CodeScene: 306 to 303; both Large Method rows (`:319` 77 and `:458` 76) and the file's `:1` Low Cohesion row cleared, none added. `engineering`: seven tests share the fixture, the repeated request and listing use the 3j145 helpers, and the file went from 662 to 479 lines (longest 57 non-blank lines, from 77). Design read: no new helper or fixture method; the `TeamScope` import removal is the only change outside the test file. A real subject split remains possible later (the five lease-code tests are not about inbound admission).

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
