# Spec 3j157: the team-visibility tests split by behavior and share send and list helpers

## 0. Status

LOCKED. Context `a2amx-team-visibility-3j157-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `83971bd` (local; `origin/develop` is `d27f3e3`). Scan baseline: `target/scratch/cand-3j156` (288 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/teams/team_visibility.rs` only. Does not touch: `tests/teams/main.rs` (its `session` wrapper over the eight-argument `common::new_team_agent` is a separate row), `team_up_remote.rs`, `team_validation.rs`, `tests/common`, any `src` file, and the tests `list_agents_reports_team_and_running_activity`, `reset_visibility_fails_before_control_from`, `invisible_exit_notifications_are_not_queued`, `mutual_agent_allow_controls_exit_notifications` and the helper `exit_session`.

Public test seam, unchanged: the daemon's `ListAgents` and `SendMessage` requests from a session client and `List` / `ListMessages` from an admin client, and their replies. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

CodeScene flags two Large Methods in this file (`:129` 70 lines, `:302` 150 lines) and the file-level Overall Function Size row. Both tests run two daemons in one function: a positive case (mutual consent shows and delivers) and a negative case (one-sided consent hides and refuses). They are two behaviors, so the negative halves become their own tests, each with its own `start_daemon`. The 150-line test is long mostly because four session setups, three list asserts and four message exchanges are written out in full; the exchanges and the list read repeat across five sites, so three small helpers carry them.

Alternatives rejected: a table-driven runner over (scope, expected) pairs (adds a row-shaped test and hides which rule failed); a fixture returning the four clients (a four-tuple of clients used by one test is a bag); splitting the positive half of `:302` into a list test and a message test (both would repeat the four session setups, which would be a new duplication row; the helpers bring the whole positive test to about 55 lines).

## 2. Target shape

Helpers, in this file, beside `exit_session`:

- `async fn listed_addresses(client: &mut Client) -> Vec<String>`: `Request::ListAgents`; the addresses of the reply's agents; panics `expected agent list` on any other reply. Callers: `:302` positive, `:302` negative, `:129` positive.
- `async fn send_note(client: &mut Client, to: &str, text: &str) -> Response`: `Request::SendMessage` with subject and message both `text`. Callers: the `:129` positive, the `:302` positive twice (accepted) and every `assert_unknown_recipient`.
- `async fn assert_unknown_recipient(client: &mut Client, to: &str, text: &str)`: `assert_eq!(send_note(..).await, Response::Failed { code: "unknown_recipient".into(), message: "unknown recipient".into() })`. Callers: five (see below).

Tests:

- `private_team_visibility_hides_other_private_teams_but_not_ungrouped`: unchanged except its `denied` block (`:70-84`) becomes `assert_unknown_recipient(&mut a, "b", "hidden").await`. Its agent-list reads keep their code (they use `agent.you`, which `listed_addresses` drops).
- `:129` splits into `mutual_allow_lets_private_teams_message_and_see_each_other` (team `a` allows `b` and `b` allows `a`; `a` sends `visible` and is `Accepted`; `b` lists and sees `a@`) and `one_sided_allow_hides_the_private_team_and_refuses_messages` (team `a` allows `b`, `b` allows nothing; `a` sending to `b` gets unknown recipient). Same names, scopes, subjects and texts as the old halves.
- `:302` splits into `mutual_agent_allow_limits_private_team_visibility_and_messaging` (keeps its name; the four sessions, the list of `a-architect` with the three visible and one hidden address, the two accepted exchanges, the two refused ones) and `one_sided_agent_allow_hides_the_agent_and_refuses_messages` (`a-architect` names `b-architect`, `b-architect` names nobody; `a` lists, sees its own `a-architect@` (a new assert: without it an empty list would pass the absence check; a strengthening of the old half, not a weakening) and does not see `b-architect@`; sending `one-sided` is refused).
- The new tests keep `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]` like their file, each with its own `common::start_daemon()`; `dir` stays bound (clients connect from it); the `_daemon` guard stays as the old halves had it (these tests never called `shutdown`).

Test count in `tests/teams`: 24 before, 26 after.

## 3. Claims about the existing code

| Claim | Where | How verified |
| --- | --- | --- |
| The file has seven tests; `:129` is 70 and `:302` 150 non-blank lines, plus an Overall Function Size row at `:1` | `target/scratch/cand-3j156/findings.tsv` rows for `team_visibility.rs` | read |
| `team_visible` needs mutual team allow for two private teams; `agent_visible` needs both session agents lists | `src/messaging.rs:374-393` | read |
| An invisible recipient is answered `unknown_recipient` / `unknown recipient` | `src/daemon/admission.rs:135-137` | read |
| `Request::SendMessage` has exactly `to`, `subject`, `message` | `tests/teams/team_visibility.rs:70-75` | read |
| The old test names appear only in `team_visibility.rs` and the locked historical spec 3ht (it cites `mutual_allow_is_required_for_private_team_message_visibility` by name; no edit, locked history) | `rg` over the tree | probed, read by the consultant |
| `tests/teams` lists 24 tests: 8 `team_up_remote`, 8 `team_validation`, 7 `team_visibility`, and 1 `common::fake_discord::tests` compiled in through `#[path]` (a static attribute count of the three files gives 23) | `cargo test --test teams -- --list` | probed |
| `messaging::visible` is pinned symmetrically by a unit test, so one-sided allow mutants on the predicate die there | `tests/messaging/paste_and_teams.rs:120-318` | read by the consultant |
| `Client` request replies for these calls need no other import than `use super::*` | `tests/teams/main.rs:1-12` | read |

## 4. Mutation plan (tester; scratch snapshot, no checkout mutation)

Product mutants, each with its killing test named: `team_visible` mutual-allow reduced to one side (the `b.allow` clause dropped): `one_sided_allow_hides_the_private_team_and_refuses_messages`; the `a.allow` clause dropped instead: NOT killed by any test of this file (the one-sided integration test sends from the allowing side, so the mutant still answers false), but killed by the unit test `team_visibility_is_symmetric_and_defaults_to_public_for_ungrouped` in `tests/messaging/paste_and_teams.rs` (the `allow_a` against private `b` row, asserted both ways); the integration tests pin the admission path, that test pins the predicate; the tester names it and does not ledger it; `agent_visible` `&&` changed to `||`: `one_sided_agent_allow_hides_the_agent_and_refuses_messages` and the unit test's `one_sided_a`/`one_sided_b` rows; the `ListAgents` filter in `src/daemon/views.rs` (`messaging::visible` removed or made true): the positive agent test's `b-developer@` absence and test 1's `b@` absence; the same-team arm of `team_visible` (`messaging.rs:376` `=> true` made false): the positive agent test (`a-developer@` listed); `agent_visible` made always false: the positive agent test; the visibility check in `routable_recipient` (`admission.rs:135`) removed: every `assert_unknown_recipient` test; the unknown-recipient message text changed: any one of them (the helper's exact `Response::Failed` equality). Also the helpers' own pins: `listed_addresses` returning an empty vector kills the positive list asserts (and the one-sided agent test only through the own-address assert below); `send_note` using the wrong recipient kills the accepted exchanges. A mutant on a path that re-executes the binary is not allowed.

## 5. Acceptance

- `cargo test --test teams -- --list` shows 24 tests before and 26 after; the two old halves keep their behavior and no old test is gone except by the split above.
- `cargo test --test teams` passes twice in a row; `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression. The developer reports the rustfmt non-blank line count of each new test and helper; each stays under 70.
- Architect: whole-tree scan against `cand-3j156` shows the two Large Methods and the Overall Function Size row of this file gone and no row added; no row added, except a Code Duplication row among the new tests of this file (the positive and one-sided halves share a start-daemon, two-session, one-send skeleton), which is accepted debt with that reason if it appears (do not merge the tests into a table-runner to dodge it).

## 6. Out of scope

`tests/teams/main.rs` `session` argument count; the other tests of this file; a shared `generic_session` for `exit_session` (it carries its own literal); any behavior change.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The draft predicted the `a.allow`-dropped mutant would survive and go to the ledger; an existing unit test (`tests/messaging/paste_and_teams.rs`, symmetric both ways) kills it. My claim was recalled, not probed | Plan corrected: the integration tests pin the admission path, the unit test pins the predicate; no ledger row |
| Draft review | consultant | The one-sided agent test asserted only an absence, which an empty list also passes | An own-address assert added (a strengthening, named as one) |
| Draft review | consultant | Mutation plan missed the `ListAgents` filter (`views.rs`) and the same-team arm of `team_visible`; acceptance said both "no row added" and "a duplication row is accepted" | Both mutants named; acceptance reworded |
| Draft review | consultant | Claimed a static count of 23 tests, so 24 to 26 was wrong | Refuted by `--list` (24): one test comes from the `common::fake_discord` module compiled in through `#[path]`; the spec states it |
| Draft review | consultant | Claims row said 3ht names only the behavior; it cites the old test name | Row corrected (locked history, no edit) |
| Architect review | architect | The consultant's hand count for the positive agent test was about 47 lines; the developer measured 67 (rustfmt expands every multi-line assert) | Under 70 and the scan agrees; recorded as a thin margin, no change |

Times: not measured for this spec.

Mutants (tester, one scratch snapshot, soft `ulimit -S -u`, daemon count never above the start): product mutants all killed: `team_visible` `b.allow` dropped (one-sided private-team test), `a.allow` dropped (only by the messaging unit test, as corrected), same-team arm made false and `agent_visible` always false (positive agent test), `agent_visible` `&&` to `||` and the `ListAgents` filter made true (one-sided agent test), the `routable_recipient` visibility check removed and its message changed (one-sided private-team test). Test-side mutants: `listed_addresses` empty is killed by three tests, including the new own-address assert; `send_note` with a different subject survives (unobservable: nothing reads the subject back); `assert_unknown_recipient` weakened to the code only survives, which is a test change, not a gap: the real helper's exact equality is what kills the product mutant on the message text. Nothing added to the verification ledger. Two malformed setups and one no-op the tester discarded and did not credit.

CodeScene: 288 to 285: both Large Methods (`:129` 70 lines, `:302` 150 lines) and the file's Overall Function Size row cleared; no row added (no duplication row appeared among the new tests). `engineering`: each of the two tests ran a positive and a negative case on two daemons; the negative halves are named tests of their own, and three helpers (list addresses, send a note, assert unknown recipient) carry blocks that were written out in full at 8, 5 and 3 sites. Formatted non-blank lines: positive agent test 67, one-sided agent 34, the two private-team tests 26 and 23, helpers 6 to 10.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
