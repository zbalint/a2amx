# Spec 3j156: the team-validation tests split by behavior and share session helpers

## 0. Status

LOCKED. Context `a2amx-team-validation-3j156-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `0e580f2` (local; `origin/develop` is `d27f3e3`). Scan baseline: `target/scratch/cand-3j155` (290 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/teams/team_validation.rs` only. Does not touch: `tests/teams/main.rs`, `team_up_remote.rs`, `team_visibility.rs`, `tests/common`, any `src` file, and `:202` `new_session_team_validation_messages_and_precedence`; in `:133` `daemon_validates_agent_allow_without_affecting_team_scope_consistency` only the one `too_many` builder at `:172` changes (to `other_agents(17)`, so the helper does not leave its own duplicate behind).

Public test seam, unchanged: the daemon's `NewSession` control request over an admin client and its replies (`Created`, `Error { message }`), `Request::Kill`, `Request::List`. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

Two Large Method rows in `tests/teams/team_validation.rs` (`cand-3j155/findings.tsv`):
- `:4` `live_team_settings_are_consistent_until_the_first_member_exits`, 107 lines: three inline `NewSession` literals that are field for field the existing `new_session_request(name, team)` at `:112` (argv `sh -c "sleep 30"`, 40x10, no cwd, `Harness::Generic`, `Deliver::Hold`, everything else empty or `None`), and two kills with an eleven-line `assert_eq!` each.
- `:259` `new_session_team_conflict_precedes_in_use_name`, 165 lines: five behaviors on one daemon: (a) a team settings conflict is reported before an in-use name (`:262-275`); (b) the session allow list rules and their messages (`self`, `repeat`, `public`, `cap`, `valid-owner` rows of the table at `:280-348`); (c) the precedence among team and session rules (`repeat-over-cap`, `allow-self-over-bad-agent`, `team-validity-before-trailing-dash`, `trailing-dash-before-allow-private`, `cap-before-bad-agent-entry`); (d) a natural exit of a team member clears the settings conflict (`:362-391`); (e) differing team allow lists conflict while identical lists are accepted (`:393-426`).

Target shape (one file; each old step lands exactly once, row text and order within a table unchanged):
- Helpers next to `new_session_request` (all in this file):
  - `fn other_agents(count: usize) -> Vec<String>`: `other-0 .. other-{count-1}`; the `(0..N).map(|index| format!("other-{index}")).collect()` repeats at `:172`, `:277` and `:337` (the last chains `"Bad_Name"`); callers: (b) `cap`, (c) `repeat-over-cap`, (c) `cap-before-bad-agent-entry` (`other_agents(16)` chained with `"Bad_Name"`), and the `:172` builder in the untouched-otherwise `:133` test (adopted in the same change: one expression, no behavior change).
  - `async fn assert_new_session_refused(admin: &mut Client, name: &str, team: TeamScope, expected: &str)`: `new_session_request(name, team)` and the exact `Response::Error { message: expected }` assertion, with `name` as the assertion label (the loop's `"{name}"` at `:358`). Callers: (a), the (b) loop, the (c) loop, (e) differing lists.
  - `async fn create_team_session(admin: &mut Client, name: &str, team: TeamScope) -> String`: `new_session_request(name, team)`, returns the id of `Response::Created { session }`, panics with `{other:?}` otherwise. Callers: test 1 (`same`, `after_exit`), (a), (d) `next`, (e) `allow-one` and `matching_allow`.
- `live_team_settings_are_consistent_until_the_first_member_exits` keeps its name and uses `session(..)` for `first` (unchanged, its `_first` client stays alive), `assert_new_session_refused` for `second` with the different settings (message `team a is already running with different settings`), `create_team_session` for the same-settings `second` (its id is killed later), the two kills as one loop `for session in [first_id, same_id] { assert_eq!(admin.request(Request::Kill { session, now: true }).await.unwrap(), Response::Ok); }` (two adjacent uses in one test, so no helper), and `create_team_session` for `third`.
- The `:259` test is replaced by five tests, plain `#[tokio::test]` as the original (test 1 keeps its multi-thread flavor), each with its own `common::start_daemon()`, its `dir` kept bound (the clients connect with `dir.path()`, and (d)'s `eventually` probe opens a fresh client from it) and a final `daemon.shutdown()` as the original did:
  - (a) `team_settings_conflict_is_reported_before_the_name_in_use`: create `worker` in private team `a`, then the same name with a public `a`: refused with `team a is already running with different settings`.
  - (b) `new_session_session_allow_rules_are_refused_with_their_messages`: the table rows `self`, `repeat`, `public`, `cap`, `valid-owner`, text and team scopes verbatim; the loop calls `assert_new_session_refused`.
  - (c) `new_session_validation_rules_are_checked_in_a_fixed_order`: the rows `repeat-over-cap`, `allow-self-over-bad-agent`, `team-validity-before-trailing-dash`, `trailing-dash-before-allow-private`, `cap-before-bad-agent-entry`, verbatim.
  - (d) `a_natural_member_exit_clears_the_team_settings_conflict`: the `short` session (argv `true`, private team `exited-team`) is created from `new_session_request` with the argv replaced (the existing `if let` mutation), the wait until it has exited (`common::eventually`, the closure unchanged), then `create_team_session` for `next` with the public settings.
  - (e) `differing_team_allow_lists_conflict_and_identical_lists_are_accepted`: `allow-one` with `["b"]` created, `allow-two` with `["c"]` refused with `team allow-team is already running with different settings`, `allow-two` with `["b"]` created.
- The split of the table into (b) and (c) is by rule family: (b) pins the individual session-level messages, (c) pins which rule wins when two apply. Each row moves intact, with its own name and label; no row is added or dropped.

Is this what a senior would write without the finding? A 165-line test with five unrelated behaviors on one daemon, and a 107-line test whose three requests are already a helper in the same file, are the cases the AGENTS.md rules name ("add a named test for the behavior"). Each helper has two or more callers and a domain name; none is a pass-through (they fix the request, the assertion and the failure message). The pre-lock consultant is asked to judge this honestly, including whether the (b)/(c) split is by a real rule family and not by line count.

Tag: `engineering` (to be confirmed by the consultant's design read).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| The two rows and their line counts are as stated | `findings.tsv` | probed |
| The three literals at `:17-34`, `:44-61`, `:89-106` equal `new_session_request(name, team)` at `:112-130` field for field except name and team | `team_validation.rs` | read |
| `Request::Kill` occurs only in test 1 within `tests/teams`; `now: true` removes the session from the registry (`src/daemon/launch.rs:498-503`) | `rg -c`, source | probed, read by the consultant |
| The 17 and 16 `other-{index}` builders are at `:172`, `:277`, `:337` | `rg` | probed |
| Rows are independent of the `worker` session and team `a` (they use teams `b`, `c`, `Bad_Name`, `Bad-`, `a-`) | table at `:280-348` | read; the consultant is asked to falsify |
| The error order is fixed in `src/daemon/session_request.rs:120-175` and the settings conflict is checked in `src/daemon/launch.rs:301-324` | source | read |
| `new_session_team_conflict_precedes_in_use_name` is named in `docs/specs/spec-3ia-session-request-tidy.md` only (a locked, historical spec) | `rg` | probed |
| `tests/teams/main.rs` provides `session`, `scope`, `scope_with_agents` and the imports (`Client`, `Request`, `Response`, `NewSession`, `Harness`, `Deliver`, `TeamScope`) via `use super::*` | `main.rs:1-60` | read |

## 3. Out of scope

`daemon_validates_agent_allow_without_affecting_team_scope_consistency` (`:133`, adopting `other_agents` and the helpers there is a follow-up), `new_session_team_validation_messages_and_precedence` (`:202`), the `session` helper's six arguments (`main.rs:28`), any change to a table row, a message text or the `eventually` closure, any `src` file.

## 4. Acceptance

- `cargo test --test teams -- --list`: the old name `new_session_team_conflict_precedes_in_use_name` gone and the five new names present (total +4: 20 before, 24 after; the developer states the counts); `live_team_settings_are_consistent_until_the_first_member_exits` unchanged in name; every old step and every table row lands exactly once (the developer maps them, rows counted: (b) 5 + (c) 5 = the old 10).
- `cargo test --test teams` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`; no added suppressions; every import the removed code used re-checked.
- Whole-tree scan against `target/scratch/cand-3j155`: the two rows gone, no row added (a Code Duplication row between (b) and (c), whose loops are alike, would be reported; the loops call one helper so the bodies are short).
- Mutation pass (tester, scratch snapshot, no path re-executing the binary): `src/daemon/launch.rs:317-324` the settings check removed, or moved after the name check (killed by (a)), `:306` `existing.allow != scope.allow` dropped (killed by (e)), `existing.private != scope.private` dropped (killed by test 1 and (a)), `session.exit_code().is_none()` removed at `:303` (killed by (d) ONLY: a kill removes the session from the registry, so test 1 cannot see it); `src/daemon/session_request.rs`: the `> 16` cap at `:164` changed to `> 17` ((b) `cap`), the session self-name message `:171` ((b) `self`), the team self-name message `:152` ((c) `allow-self-over-bad-agent`), the shared repeat check (`validate_allow_entries`, (b) `repeat` and (c) `repeat-over-cap`), the session `!scope.private` guard at `:160` ((b) `public`; the team guard at `:145` is killed only by `:202`, outside this spec), the trailing-dash check at `:142`, the order of the cap and the entry validation ((c) `cap-before-bad-agent-entry`), the order of the team and session checks at `:73`/`:74` ((c) `repeat-over-cap`, `allow-self-over-bad-agent`), the `validate_name` and trailing-dash order ((c) `team-validity-before-trailing-dash`); each mutant is run on the named test only and its killing row named. The tester names the sites against the tree.
- No live doc changes: the old test name appears only in locked historical specs (3ia, 3fi). A Code Duplication row between (b) and (c) (same skeleton, different table) is accepted debt if it appears: do not merge the tables or add a table-runner helper to dodge it.
- Developer evidence: `--list` before and after, the rustfmt non-blank line count of each new test and helper, each under 70.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The draft's `kill_now` helper had two adjacent callers in one test: a single-test helper that cuts lines | Replaced by an inline loop over the two ids |
| Draft review | consultant | `other_agents` was added while the identical builder at `:172` stayed: a half-migration | The `:172` builder adopts the helper in the same change (scope widened by that one expression) |
| Draft review | consultant | Mutation plan: test 1 cannot kill the `exit_code().is_none()` filter (a kill removes the session from the registry); the `!scope.private` guard site was ambiguous (`:145` team guard, `:160` session guard); line anchors drifted | Plan corrected: the filter is killed only by the natural-exit test; `:160` named; `:145` is killed only by the untouched `:202` test |
| Draft review | consultant | Missing for the developer: the five tests are plain `#[tokio::test]`, `dir` stays bound, expected counts 20 to 24 | Added to section 1 and section 4 |
| Draft review | consultant | Name nit: the (b) test pins list rules, not only entry rules | Renamed `new_session_session_allow_rules_are_refused_with_their_messages` |
| Tester pass | tester (gpt-5.6-luna) | Its first snapshot parity check resolved `../..` to the checkout's `target/` directory; no mutant ran on it | Disclosed, snapshot recreated, parity re-checked with an absolute path; not credited |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, daemon guard never approached, checksum unchanged): 14 product mutants, all killed: the settings check removed and moved after the name check ((a)), `existing.allow` ((e)), `existing.private` (test 1), the `exit_code` filter (the natural-exit test only; test 1 passes it), the cap, the session and team self-name messages, the shared repeat check ((b) and (c)), the session private guard, the trailing-dash guard, the cap and entry order, the team and session call order, the team name and trailing-dash order. The team private guard (`session_request.rs:145`) is killed only by the untouched `:202` test, as predicted. No survivors; nothing added to the verification ledger.

CodeScene: 290 to 288. Both Large Method rows (`:4` 107 lines, `:259` 165 lines) cleared; no row added (no duplication row between the two table tests appeared). `engineering`: a 165-line test with five behaviors on one daemon becomes five named tests; the three inline literals become the file's existing `new_session_request`; three helpers with two to five callers each, none a pass-through. The (b)/(c) split is a real rule family: single violations against two violations pinning which rule wins. Formatted non-blank lines: test 1 31, (b) 39, (c) 47, the others 13 to 25.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
