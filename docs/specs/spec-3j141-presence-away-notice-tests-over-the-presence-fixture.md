# Spec 3j141: the away-notice tests run on `PresenceFixture` with two notice helpers, and the 155-line body test becomes two tests

## 0. Status

LOCKED. Context `a2amx-presence-away-notice-3j141-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `1d4d4bd`. Scan baseline: `target/scratch/cand-3j140` (325 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/presence/away_notice.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/presence/main.rs` and the other presence files, `tests/common/`.

Public test seams, unchanged: the daemon over `Client` (confined daemon, gateway pairing, attach, `ListMessages`, `ListAgents`). Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j140/findings.tsv` for `tests/presence/away_notice.rs`: Large Method at `:55` (87 lines), `:144` (129), `:275` (155); Code Duplication at `:3` and `:37` (`message_infos` and `message_subjects` are the same request).

The three tests set up their own confined daemon, sender sessions, gateway pairing and 40x10 plain attaches by hand, although `PresenceFixture` (`tests/presence/main.rs:19`) already does exactly that for `owner_presence.rs` (11 uses): `start(limits, scope)`, `sender(name, mode)` (a remote Hold-delivery session in the team `team_scope(scope)` plus a token client), `pair()` (gateway pairing for the same scope), `attach(session, size)` (plain attach), `shutdown()`. The tests also repeat two probes by hand: "poll up to 100 times, 100 ms apart, until the session has an owner-away notice" (old `:105-117` in test 1, `:206-217` in test 2, `:378-389` in the body test, which polls the output file instead) and "has/count the owner-away notices of a session" (test 1 once, test 2 five times: two `is_empty` checks at `:170` and `:236` and three `len == 1` at `:228-234`, `:254-260`, `:264-270`; test 3 twice).

**Two helpers in `away_notice.rs`** (private; each has several callers):

```rust
/// The owner-away notices a session has received so far.
async fn presence_notices(admin: &mut Client, session: &str) -> Vec<a2amx::wire::MessageInfo>

/// Polls up to 100 times, 100 ms apart, until the session has an owner-away notice; panics
/// with "owner-away notice arrives" past that.
async fn wait_for_presence_notice(admin: &mut Client, session: &str) -> Vec<a2amx::wire::MessageInfo>
```

`presence_notices` is the `ListMessages` request of the old `message_infos` (same match and panic text) filtered by `subject == messaging::PRESENCE_SUBJECT`. `message_infos` and `message_subjects` are both deleted: every old `message_infos` use (`:336`, `:358`, `:395`, `:418`) and every `message_subjects` use becomes `presence_notices` (`.is_empty()`, `.len()`, or the filtered list for the `from`/`to` check). Keeping `message_infos` would leave a one-caller helper. The polling interval stays 100 ms and the count 100 (the old loops' 10 s ceiling); `poll_until` (20 ms steps, 2 s) is not used, because the first notice needs the daemon's one-second presence poll.

**Test 1** (`away_notice_is_sent_only_to_the_transitioning_session`): `PresenceFixture::start(limits, "presence-notice-sessions")`, `fx.sender("notice-session-a", RemoteMode::Both)`, `fx.sender("notice-session-b", RemoteMode::Both)`, `let _gateway = fx.pair().await`, attaches through `fx.attach(.., Size { cols: 40, rows: 10 })`. The remaining steps (1.2 s sleep, viewer `Mode`, `Redraw`, `receive_data`, wait for the notice of a, 1.2 s sleep, b has none, drops, shutdown) are unchanged except that the poll loop is `wait_for_presence_notice` and the b check is `presence_notices(..).is_empty()`.

**Test 2** (`away_notice_is_fixed_and_sent_once_to_remote_sessions_only`): the fixture with `away_secs: 3` and scope `"presence-notice"`, the sender through `fx.sender("notice-sender", ..)`, `fx.pair()`; the non-remote local session keeps `create_confined_with_token(&mut fx.admin, local_fixture.path(), "notice-local", None, None, Harness::Generic, Some(Deliver::Hold))` and its token client (`Client::connect_addr(fx.daemon.addrs()[0], ..)`; `fx.daemon` is a private-by-module field readable inside `tests/presence`, the same crate). Every attach is `fx.attach`. The three `len == 1` assertions use `presence_notices(..).len()`, the two "no notice" assertions `.is_empty()`. Every `let _gateway = fx.pair().await;` binds the gateway client for the test's whole length, as the old `gateway` variable did (the notice behaviour with the gateway connection dropped was not probed, so do not drop it). Steps and sleeps unchanged. Hand count after the change: about 62 non-blank lines; if the scan shows the row stays, the developer moves the final return/detach/3.5 s block into a test of its own named `away_notice_is_not_repeated_after_the_owner_returns_and_leaves`, which starts by waiting for the first notice, and reports it.

**Test 3** (155 lines) has two parts that share one session: the part that pins the body (owner state `away` for an observer before and during a plain attach, no notice yet; viewer attach; body text, `from`, `subject`, envelope; notices list with `from` and `to`), and the tail that returns with take-over and checks the count stays 1 after 3.5 s. It becomes two tests, sharing one new helper (two callers):

```rust
/// A confined remote session (name, team scope) that enables bracketed paste and then writes
/// everything it receives to `output`; Auto delivery so the notice reaches the file.
async fn create_body_session(fx: &mut PresenceFixture, name: &str, output: &Path) -> String
```

It holds the `NewSession` literal (`sh -c "printf '\033[?2004h'; exec cat > \"$OUT\""`, `cols: 120`, `rows: 10`, `env OUT`, `deliver: Some(Deliver::Auto)`, `remote: Some(RemoteMode::Both)`, `team: Some(team_scope(&fx.scope))`, the `Request::Confine` wrapper) and returns the created id; its `cwd` is the fixture directory of the output file's parent.

1. `away_notice_body_matches_the_fixed_operator_message`: fixture `away_secs: 0`, scope `"presence-body"`, old `:275-402` (to the `notices[0].to` assertion), then drops and shutdown. The observer (old `:320-333`) is `let (_observer_id, mut observer) = fx.sender("presence-observer", RemoteMode::Both).await;` after `fx.pair()`. The `EXPECTED_BODY` constant moves to a module `const`; the poll's `contains` check (old `:381`) and the assertions against the envelope body and `messaging::OWNER_AWAY_BODY` use it.
2. `away_notice_is_not_repeated_when_the_owner_returns_with_take_over`: fixture with `away_secs: 0`, scope `"presence-return"`, `create_body_session`, `fx.pair()`, a plain attach, 1.2 s sleep, drop, viewer attach (`AttachMode::Viewer { top_rows: 0 }`, 120x10), `wait_for_presence_notice`, then the old tail (old `:403-425`): `Client::attach(.., force = true, 120x10, AttachMode::Plain)` (`fx.attach` hard-codes `force = false`, so this one stays hand-built), 3.5 s sleep, the notice count is 1; drops, shutdown. The plain attach, the 1.2 s sleep, the drop and the viewer attach reproduce how the old test made the owner go away and triggered the notice: the sleep must stay, because the daemon's one-second presence poll has to see the owner present before the drop can be an away transition. Both tests need a viewer attach (`AttachMode::Viewer { top_rows: 0 }`, 120x10, not expressible through `fx.attach`), so a second private helper holds it:

```rust
/// A viewer attachment (120x10) of the session; it is not interactive, so it never counts as presence.
async fn attach_viewer(fx: &PresenceFixture, session: &str) -> Attachment
```

(two callers, the two new tests; it is not a line-count helper, it is the one attach shape the fixture lacks).

What the split loses: nothing the old test pinned (every old step of the body test lies in one of the two new tests: owner state, no early notice, the plain attach, the body file, the envelope and notice list in the first; the force return and the final count in the second, which also ends on a count that fails on a duplicate). The first new test keeps the observer owner-state checks and the exact body; the second keeps the force return. The old test ran both on one daemon; each now has its own, which is what the other presence tests do.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows at `away_notice.rs:3`, `:37`, `:55` (87), `:144` (129), `:275` (155) | `findings.tsv` | probed |
| `PresenceFixture` fields `admin`, `daemon`, `scope` readable from the `away_notice` module (child module of the crate root, private fields visible to descendants of the defining module) | `tests/presence/main.rs:19-25`, `mod away_notice;` at the end of `main.rs` | read; `owner_presence.rs` already reads the private `fx.admin` and `fx.dir` (`:241`, `:275`); `fx.daemon` is not read outside `main.rs` today, same visibility rule |
| `fx.sender` creates a Generic, `Deliver::Hold`, remote session in `team_scope(scope)`; `fx.pair()` pairs for the same scope | `main.rs:34-60` | read |
| Old tests use `Size { cols: 40, rows: 10 }` for tests 1 and 2 and 120x10 for test 3 | `away_notice.rs` | read |
| The body test needs `Deliver::Auto` and a custom `NewSession`, so it cannot use `fx.sender` | `away_notice.rs:288-312` | read |
| `message_infos` and `message_subjects` are defined once, in `away_notice.rs`, with no callers in other files | `rg -n "message_subjects" tests` (hits only in `away_notice.rs`); `rg -n "fn message_infos|fn message_subjects" tests` | probed |
| `cargo test --test presence -- --list` lists 29 tests today | listing | probed |

## 3. Out of scope

- `owner_presence.rs` (`:4`, `:342`) and `remote_status.rs` (`:43`, `:137`) Large Methods: the next specs.
- `main.rs` (`PresenceFixture`) and `tests/common/`.
- The sleeps: they model the presence clock (`away_secs`, 1 s poll); no change to timing.

## 4. Acceptance

- `cargo test --test presence -- --list`: 29 before, 30 after (test 3 becomes two); 31 if test 2 also splits (the developer reports which).
- `cargo test --test presence away_notice` passes, twice in a row.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppressions.
- The architect's whole-tree scan: the three Large Method rows and the two Code Duplication rows of `away_notice.rs` are gone and none is added.
- Mutation pass (tester, scratch snapshot): change the expected subject, the expected `to` address, the count `1` to `2` in each notice count assertion, the sleep before the viewer redraw in test 1 removed (expected survivor: classify), and a product-side mutant: the daemon sends the away notice to every remote session instead of the transitioning one (killed by test 1).

## Amendment 1

The whole-tree scan of the developer's diff (`target/scratch/cand-3j140` to `cand-3j141`: 325 to 321) shows one added row, `String Heavy Function Arguments` at `away_notice.rs:1`. Cause: `create_body_session(fx, name: &str, output: &Path)` takes a `name` that both callers pass as the same literal `"notice-body"` (the `to` assertion expects `notice-body@host-a`). A parameter that never varies is not a parameter; the spec's signature asked for it in error. A scan of the file with the parameter removed (probe, discarded) gives 325 to 320 and no added row.

Change to §1 and the helper's signature: `async fn create_body_session(fx: &mut PresenceFixture, output: &Path) -> String`; the session name `"notice-body"` is a literal in the helper (`name: Some("notice-body".into())`) and the doc comment says "named `notice-body`". Both callers drop the name argument. Nothing else changes; the developer re-runs the §4 checks and reports the new counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 1 (Amendment 1, architect-found, not a BLOCKED).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | False claim that `owner_presence.rs` reads `fx.daemon` (it reads `fx.dir` and `fx.admin`) | Claims row corrected |
| Draft review | consultant | `message_infos` would keep one caller after the change (a single-caller helper) | Folded into `presence_notices`; both old helpers deleted |
| Draft review | consultant | Wrong assertion counts (three `len == 1`, two `is_empty` in test 2); `take_over` where the parameter is `force` | Counts and wording corrected |
| Draft review | consultant | The two body tests would each hand-build the same 14-line viewer attach, a likely new Code Duplication row | `attach_viewer` named in the spec |
| Draft review | consultant | Observer is `fx.sender`; the gateway client binding must stay alive; the 1.2 s sleep reason; a mutant that did not match its effect | All stated or fixed in the lock |
| Architect review | architect (Sonnet 5.5) | The spec's `create_body_session(fx, name, output)` took a name both callers pass identically; the scan showed an added `String Heavy Function Arguments` row at `away_notice.rs:1` (a probe without the parameter cleared it) | Amendment 1: the name is a literal in the helper; `engineering` (a parameter that never varies is not a parameter) |
| Tester pass | tester (gpt-5.6-luna) | A hand-copied checksum in the assignment had a typo; the tester diagnosed it, a scratch root with its plan was removed once and the plan recreated | Disclosed; no tracked state affected |

Times: not measured for this spec.

Mutants (tester, 18 run, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged): 16 killed, including both product-side mutants (the notice sent to every live session, killed by test 1's b check; the once-only guard removed, killed by test 2's final count of 1) and `force = true` to `false` (killed: the attach is refused). 2 survivors, both `unobservable`: shortening the 3.5 s sleep after the last drop in test 2 and in the return test to 100 ms (the count stays 1 because the code never repeats the notice; the sleep only widens the window in which a repeat would show, and the once-only guard mutant shows the count assertion catches a repeat). No old observable assertion was dropped (the tester mapped each).

CodeScene: 325 to 320; the three Large Method rows (87, 129, 155 lines; now 27, 48, 50 and 45 non-blank lines) and the two Code Duplication rows of `away_notice.rs` cleared; none added after Amendment 1. Tags: `engineering`: the tests use the fixture `owner_presence.rs` already uses, two domain helpers (`presence_notices`, `wait_for_presence_notice`), one session helper and one viewer-attach helper with two callers each, one `const` for the body. Design read: no pass-through helper; the single caller of nothing remains.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
