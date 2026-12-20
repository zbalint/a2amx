# Spec 3j142: the presence outbound tests share `take_outbound` and `accepted_id`, the 124-line flags test is three tests, and the remote-status tests use the fixture with two status helpers

## 0. Status

LOCKED. Context `a2amx-presence-outbound-status-3j142-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `227ab63` (spec 3j141). Scan baseline: `target/scratch/cand-3j141` (320 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/presence/main.rs` (two helpers), `tests/presence/owner_presence.rs`, `tests/presence/remote_status.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/presence/away_notice.rs`, `presence_clock.rs`, `viewers.rs`, `tests/common/`, `tests/human_inbound/`.

Public test seams, unchanged: the daemon over `Client` (confined daemon, `SendMessage` to `human:owner`, `HumanOutboundNext/Done`, `MessageStatus`, `Kill`, attach status frames). Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j141/findings.tsv`, `tests/presence`: Large Method `owner_presence.rs:4` (89 lines), `owner_presence.rs:342` (124), `remote_status.rs:43` (90), `remote_status.rs:137` (89).

**Outbound tests** (`owner_presence.rs`). Six places do "fetch the gateway's next outbound message, assert it equals this whole `HumanOutboundMessage`, mark it sent" (`Next`/`Done` at `:41`/`:58`, `:66`/`:83`, `:364`/`:378`, `:395`/`:409`, `:424`/`:438`, `:500`/`:514`: the first test twice, the flags test three times, `:477` once) and six do "the send must be `Accepted`, take its id" (`:37`, `:357`, `:388`, `:417`, `:446` (the killed send that test 3 needs for `MessageStatus`), `:490`). Two helpers in `main.rs`, next to `send_to_owner`:

```rust
/// The id of an accepted send; any other response fails the test with it.
fn accepted_id(response: Response) -> String

/// The gateway's next outbound message must be exactly `expected`; it is then marked sent.
async fn take_outbound(gateway: &mut Client, expected: a2amx::wire::HumanOutboundMessage)
```

`take_outbound` sends `HumanOutboundNext`, asserts `Response::HumanOutbound { message: Some(expected.clone()) }`, then sends `HumanOutboundDone { id: expected.id, sent: true }` and asserts `Response::Ok` (the first test already asserts `Ok`; the flags test and `:477` ignored the result, so this is slightly stricter, and the daemon returns `Ok` there). Callers keep the message literal (it is the test's data; no six-argument constructor). `accepted_id` replaces the `let Response::Accepted { id, .. } = .. else { panic!(..) }` forms in the tests this spec rewrites, not the others in the file. In the first test the binding for the `"while away"` send is `away_id` (not `accepted_id`, which would shadow the function).

**`interactive_presence_accepts_human_send_with_warning_then_allows_grace` (`:4`, 89 lines)** adopts both helpers (`:37` `accepted_id`, the two fetch blocks `take_outbound`); the `:20` match keeps its own form, because it also checks the owner-present warning text. Hand count about 58 non-blank lines.

**`human_outbound_next_sets_owner_away_and_sender_receives_and_skips_ineligible` (`:342`, 124 lines)** pins three behaviors on one daemon. It becomes three tests, each with its own daemon, adopting the helpers; test 1 keeps `away_secs: 1` (its 1.3 s sleep depends on it), tests 2 and 3 use `Limits::default()` because neither depends on the away window:

1. `human_outbound_next_reports_owner_away_false_while_attached_and_true_after_detach`: scope `"presence-flags"`; sender `both-sender` (`Both`); attach, send `attached`/`while attached`, `take_outbound` with `owner_away: false, sender_receives: true`; drop the attachment, sleep 1.3 s, send `detached`/`after detach`, `take_outbound` with `owner_away: true, sender_receives: true`. The comments of the old test's first two steps stay.
2. `human_outbound_next_reports_a_send_only_sender_as_not_receiving`: scope `"presence-send-only"`; sender `send-only-sender` (`Send`), never attached; send `send-only`/`from send-only`, `take_outbound` with `owner_away: true, sender_receives: false`.
3. `human_outbound_next_skips_a_killed_sender_and_marks_it_undeliverable`: scope `"presence-killed"`; sender `both-sender` (`Both`); send `killed`/`should be skipped`, `Kill { now: true }` of the session answers `Ok`, `HumanOutboundNext` answers `HumanOutbound { message: None }`, `MessageStatus` of the message is `undeliverable`.

What the split loses: nothing the old test pinned except the FIFO position of the later messages behind the earlier ones, which no step asserted (each fetch was `Done` before the next send). Owner presence is tracked per sender session (`owner_cause` looks the sender session up in `self.presence`, `src/daemon.rs:160-174`; `next_eligible_human` derives `owner_away` from it, `src/daemon/admission.rs:344-354`): a session that was never attached has no interactive count and no grace, so test 2's `owner_away: true` does not depend on the away window or on any other session; test 3 needs no presence at all.

**The `:477` test** (`human_outbound_next_reads_owner_away_at_fetch_time_after_detach`) adopts `accepted_id` and `take_outbound` (not a row today; the sixth caller of each). `take_outbound` and `accepted_id` therefore have six callers each across the first test, the three new tests and the `:477` test.

**Remote-status tests** (`remote_status.rs`). Both tests build a confined daemon, sessions, an admin client, pairing and 40x10 `AttachMode::Status { top_rows: 0 }` attaches by hand (five attaches: two in test 1, three in test 2), and test 1 asserts the whole `RemoteStatus` that `remote_status_until(.., predicate)` returned four times (`:72`, `:100`, `:111`, `:122`). They run on `PresenceFixture`:

- `PresenceFixture::start(Limits::default(), "status-remote")` (equal to `start_confined_daemon()`: `common/mod.rs:81-83`) in test 1 and `PresenceFixture::start(common::limits_with(1, 60), "status-expiry")` in test 2; `fx.sender(name, mode)` for the sessions (the second test's two `Send` sessions `status-expiry` and `status-late` are in the same team scope, as the old `team` clone was); the non-remote `status-local` session keeps `create_confined_with_token(&mut fx.admin, ..., None, None, ...)`; `fx.pair()` replaces `gateway` plus `issue_and_redeem`; test 1's reconnected gateway keeps `common::gateway(fx.dir.path(), fx.daemon.addrs()[0])`; `common::issue_code(&mut fx.admin, &fx.scope)` stays.
- Two private helpers in `remote_status.rs`:

```rust
/// A status-mode attachment (40x10) of the session.
async fn attach_status(fx: &PresenceFixture, session: &str) -> Attachment

/// Waits for the status frame whose remote part equals `expected` (the old callers waited on the
/// lease and gateway fields and then asserted the whole value).
async fn wait_for_remote(attachment: &mut Attachment, expected: RemoteStatus)
```

On failure the new wait times out after 5 s with the poll-window message where the old assert printed the actual value at once: accepted. `fx.sender` also opens a token client the old remote_status tests discarded; the arguments are the same (`Some(mode)`, the team scope, Generic, Hold), and the extra agent connection is not expected to change lease or gateway status (not probed in `src/daemon`; the tests decide). `attach_status` stays private and fixed at 40x10 status mode: extending `fx.attach` with a mode would touch its 17 out-of-scope callers. `wait_for_remote` is `remote_status_until(attachment, |remote| *remote == expected).await` and returns nothing: it replaces the four test-1 call-and-`assert_eq!` pairs that wait on `lease`/`gateway` fields and then compare the whole `RemoteStatus` (`RemoteStatus` is `PartialEq + Debug`, the old `assert_eq!` needs both; the helper needs `PartialEq` only). The first wait now waits for `{ lease: None, gateway: false }` where the old one waited for `lease == None` and then asserted the same whole value: the same end state, a stricter wait. `remote_status_until` stays: test 2's two waits (`lease == Active`, `lease == Ended`) still use the predicate form, since they assert only the lease. Hand counts: test 1 about 46, test 2 about 50 non-blank lines.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `owner_presence.rs:4` (89), `:342` (124), `remote_status.rs:43` (90), `:137` (89) | `findings.tsv` | probed |
| `start_confined_daemon()` is `..._with_limits(Limits::default())` | `tests/common/mod.rs:81-83` | read |
| `team_scope(name).name == name`, so `common::issue_code(&mut admin, &team.name)` equals `fx.scope` | `tests/common/mod.rs:209-216` | read |
| `HumanOutboundDone { sent: true }` after its own `Next` returns `Ok` | `src/daemon/admission.rs:379-445` | read |
| Six `HumanOutboundNext` + `Done` pairs in the file (`:41`/`:58`, `:66`/`:83`, `:364`/`:378`, `:395`/`:409`, `:424`/`:438`, `:500`/`:514`); the `Done` result is ignored at `:377-383`, `:408-414`, `:437-443`, `:513-516` and asserted `Ok` at `:58-69` and `:83-90` | `rg -n "HumanOutbound(Next\|Done)" tests/presence` | probed by the consultant |
| `Response::Accepted` destructurings at `:20, 37, 109, 139, 145, 178, 213, 224, 254, 357, 388, 417, 446, 490` | `rg -n "Accepted" tests/presence/owner_presence.rs` | probed |
| 30 tests in `presence` today | `cargo test --test presence -- --list` | to probe at the start (30 after 3j141) |
| `PresenceFixture` fields `admin`, `dir`, `daemon`, `scope` are readable from child modules | `tests/presence/main.rs:19-25`; 3j141 used them | read |

## 3. Out of scope

- The other tests in `owner_presence.rs` (their `Response::Accepted` matches stay), `remote_ineligible_sender_is_refused_during_owner_presence` (`remote_status.rs:229`), `presence_clock.rs`'s two Code Duplication rows, the `human_inbound` outbound tests (they have their own 164-line row and send `sent: false`).
- Moving the helpers to `tests/common`: a later spec can lift them if `human_inbound` adopts them.

## 4. Acceptance

- `cargo test --test presence -- --list`: 30 before, 32 after (the flags test becomes three); the old name gone, three new names present.
- `cargo test --test presence`: all pass, twice in a row.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppressions.
- The architect's whole-tree scan: the four Large Method rows are gone and none is added.
- Mutation pass (tester, scratch snapshot): `take_outbound` asserts a different `owner_away`/`sender_receives` in each of the four messages that carry one; each `subject`/`body`/`from` literal changed; `Done` result expectation; `accepted_id`'s non-`Accepted` arm (classify as unobservable: every send in these tests is accepted); the 1.3 s sleep removed in test 1 (expected kill: `owner_away` stays false); the kill step removed in test 3; `wait_for_remote` expecting `gateway: true` where the gateway is dropped; `Ended` expectation changed; product-side: `HumanOutboundNext` reports `owner_away` computed at accept time instead of fetch time (killed by the `:477` test), the daemon fetches ineligible sessions' messages.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | Wrong rationale: owner presence is per sender session, so a never-attached session is always away; the split tests 2 and 3 do not need `away_secs: 1` | Rationale rewritten with the `src/daemon.rs:160-174` and `admission.rs:344-354` anchors; tests 2 and 3 use `Limits::default()` |
| Draft review | consultant | Counts wrong: six Next+Done pairs (not five), six `Accepted` sites with `:446`, four (not three) status assertions in remote test 1 | Corrected in the spec |
| Draft review | consultant | `fx.sender` opens a token client the old remote-status tests discarded; the stricter first wait and the weaker timeout message; the dummy-arm mutant of `accepted_id` cannot be killed; a binding named like the helper | Accepted and stated; mutant pre-classified unobservable; `away_id` |
| Tester pass | tester (gpt-5.6-luna) | First batch used `--exact` with bare names (0 tests) and the next mutated wrong scratch paths; one cleanup used the wrong directory and deleted nothing | Disclosed, discarded, redone |

Times: not measured for this spec.

Mutants (tester, 31 valid, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged): 28 killed, including three product-side ones (owner presence read at accept time instead of fetch time, killed by the `:477` test; an ineligible sender's message fetched, killed by the killed-sender test; the gateway reported present always, killed by the lifecycle test). Survivors, all `unobservable`: `take_outbound` without its `Done` request (no test reads the attempt state afterwards; the old flags and `:477` tests did not either, and removing a helper step cannot fail a caller that asserts nothing after it), the `accepted_id` non-`Accepted` arm (every send here is accepted), and the `attach_status` geometry (the status assertions do not depend on it). No old observable assertion was lost (the tester mapped each; the FIFO position behind completed messages was never asserted).

CodeScene: 320 to 316; the four Large Method rows cleared (now 62, 47, 24, 31, 33, 52 and 36 non-blank lines), none added. Tags: `engineering`: six tests share the one fetch-assert-mark-sent helper and one accepted-id helper; a 124-line test is three tests with one behavior each; the remote-status tests use the fixture the file's sibling already used. Design read: no pass-through helper; no parameter that never varies.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
