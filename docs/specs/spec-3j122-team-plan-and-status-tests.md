# Spec 3j122: team reset-target and status tests are split by behavior and share one config-team agent starter

## 0. Status

LOCKED. Context `a2amx-team-plan-status-3j122-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `5bc5f9f` (spec 3j121, pushed).

Scope (may edit): `tests/team/plan_and_status.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, `tests/common/`, `tests/team/main.rs`, every other test file, and every test in `plan_and_status.rs` not named below.

Public test seams, unchanged: `team::reset_targets`, the `a2amx` binary (`team status`, `team up`, `list`) through `run_binary`, `common::new_team_agent`, `common::start_daemon`. Behavior-preserving test refactor: every input, argument vector, assertion and expected value is kept. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j121/findings.tsv` (375 findings), four rows in `tests/team/plan_and_status.rs`:

- Large Method at 29 (90 lines), `reset_targets_preserve_order_and_protect_attached_sessions`: three scenarios in one test: (a) default call skips an attached running session and keeps wanted order, (b) `explicit` or `include_attached` resets the attached session (a loop over three flag pairs, each asserting the same four-target vector), (c) an attached session that has exited reports `Exited`, not skipped. The scenarios share one `names`/`existing`/`except` setup.
- Large Method at 496 (81 lines), `status_reports_conflicts_without_a_generic_error_line`: two independent scenarios on one daemon: an exited session named in the team file (status exits 1, tells the user to `kill` it) and a running session of another team setting (exit 1, `team-mismatch`, tells the user to `team down`). Each asserts that stderr carries no generic `a2amx:` error line.
- Code Duplication at 339 and 382, `status_keeps_generic_running_note_as_the_session_id` and `status_marks_a_running_claude_session_that_is_not_ready`: both start a daemon and run the same 17-line `common::new_team_agent(..)` call that creates a running, held, private `config` team session; only the name and harness differ.

Target: (a) the reset test becomes three named tests sharing one scenario helper and one expected-value builder; (b) the conflicts test becomes two named tests; (c) one private starter for the config-team agent used by the two status tests.

Alternatives rejected: a helper wrapping `run_binary(.., ["team","status","--file","config/team.toml"])` (a pass-through over `run_binary`; the call is one statement at each of its five sites); moving the starter into `tests/common` (two users, both here; `start_fake_claude` in this file builds a similar `NewSession` by hand for a fake harness and stays untouched, it is not the same call); a table over the two status tests (they assert different outputs through different waits; two named behaviors); changing `start_fake_claude` to use the new starter (different command and env, out of scope).

## 2. Target shape

All in `tests/team/plan_and_status.rs`.

1. `reset_targets` split. A private helper builds the shared scenario and calls `team::reset_targets`:

```rust
/// `reset_targets` over five wanted names, `d` excluded and `unselected` an unmatched exclusion;
/// `c` is attached and running, `b` has exited, `a` and `d` run, `e` does not exist.
fn reset_scenario(explicit: bool, include_attached: bool) -> Vec<team::ResetTarget>
```

   Its body is the old setup (`names`, `attached`, `existing`, `except`) and the old `team::reset_targets(&names, team::ResetOptions { explicit, except: &except, include_attached }, &existing)` call, unchanged. A second private helper holds the expected vector once, parameterized by the one literal that differs between the two scenarios:

```rust
/// The expected targets of `reset_scenario`: `a` reset, `b` exited, `e` missing, and `c` as given.
fn scenario_targets(c: ResetState) -> Vec<ResetTarget>
```

   `a`, `b` and `e` are the old literal `ResetTarget { name, state }` values (`Reset { id: "a-id" }`, `Exited { id: "b-id" }`, `Missing`); `c` is `ResetTarget { name: "c".into(), state: c }`, in the order a, b, c, e. The caller passes `c`'s literal state, so nothing is computed by the code under test. The reason for it: after the split the four-element vector would otherwise be repeated in two tests, which moves a repetition CodeScene could not see inside one function into two functions where it can. The two imports `use team::{ResetState, ResetTarget};` move to module level under `use super::*;` (the old function-local `use` is deleted); the helpers and all three tests use the short names. Three tests:
   - `reset_targets_preserve_wanted_order_and_skip_an_attached_session` asserts `reset_scenario(false, false)` equals `scenario_targets(ResetState::SkippedAttached { id: "c-id".into() })`.
   - `reset_targets_reset_an_attached_session_when_explicit_or_included`: the old loop over `(false, true), (true, false), (true, true)`, each asserting `scenario_targets(ResetState::Reset { id: "c-id".into() })`.
   - `reset_targets_report_an_exited_attached_session_as_exited`: the old third block, unchanged (its own one-session setup).
   Test count 3 instead of 1.
2. `status_reports_conflicts_without_a_generic_error_line` becomes:
   - `status_reports_an_exited_session_as_a_conflict_to_kill`: its own `common::start_daemon()`; the old first half through the exited assertions and the stderr check.
   - `status_reports_a_team_setting_mismatch_as_a_conflict_to_take_down`: its own daemon; the old second half (`mismatch-up.toml` up, `mismatch-status.toml` status, the four assertions and the stderr check).
   The second half does not depend on anything from the first (a different team `x`, different session `same`, files named `mismatch-*`). Test count 2 instead of 1.
3. One private starter, used by `status_keeps_generic_running_note_as_the_session_id` and `status_marks_a_running_claude_session_that_is_not_ready`:

```rust
/// Starts a held, private `config`-team session named `name` with the given harness, as
/// `team status` sees a running team member.
async fn start_config_agent(dir: &Path, name: &str, harness: Harness)
```

   It opens its own `Client::connect(dir)` and makes the old `common::new_team_agent(&mut admin, dir, Some(name), harness, Deliver::Hold, Some(TeamScope { name: "config", private: true, allow: [], agents: [] }), &[], &[]).await` call. The two tests pass `"config-plain"` / `Harness::Generic` and `"config-worker"` / `Harness::Claude`; the team files they write and everything after are unchanged. `a2amx::messaging::TeamScope` stays spelled as today.
4. No assertion is removed, weakened or merged; no `#[allow]`, `NOSONAR` or `nosemgrep` is added. Test count in `plan_and_status.rs` 10 to 13; `tests/team` 169 to 172.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at 29 (90) and 496 (81), Code Duplication at 339 and 382 | `findings.tsv` | probed |
| 2 | the reset test has three scenarios sharing `names`, `existing`, `except`; the third builds its own one-session setup | `plan_and_status.rs:29-118` | read |
| 3 | the conflicts test's second half uses no variable from the first half except `dir` | `plan_and_status.rs:496-575` | read |
| 4 | the two status tests share the 17-line `new_team_agent` call apart from name and harness; `start_fake_claude` (426) builds its own `NewSession` and stays | `plan_and_status.rs:339-420, 426-462` | read |
| 5 | the only callers of `team::reset_targets` are production `src/commands/team.rs:847` and this file's reset test (no other test); no other file names the three old tests; the old names occur in `docs/` only in `spec-3ex` range rows | `rg -n` over `src tests docs` | probed |
| 6 | `tests/team` lists 169 tests; `plan_and_status.rs` has 10 | `-- --list`, `rg -c` | probed |
| 7 | `docs/verification-debt.md` has no row for `plan_and_status.rs` | `rg` | probed |

## 4. Out of scope

The other tests in the file (including the Low Cohesion row, the `summary` fixture and `start_fake_claude`); the other `tests/team` files.

## 5. Acceptance

- `cargo test --test team` passes twice (169 to 172); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "ResetTarget \{" tests/team/plan_and_status.rs` finds exactly 5 lines (four in `scenario_targets`, one in the exited-attached test); `rg -n "common::new_team_agent" tests/team/plan_and_status.rs` finds exactly one call, inside `start_config_agent`.
- Every input text, argument vector, asserted string and expected vector of the old tests is present in the new ones (architect compares from `git diff -U0`).
- Whole-tree scan against `target/scratch/cand-3j121`: the four rows cleared, nothing added.
- Tester mutation pass in a scratch snapshot, hand mutants in `src/` only (no `cargo-mutants` bulk run): in `team::reset_targets` the attached check dropped / applied when `explicit` / applied when `include_attached`, the `except` filter dropped, wanted order not kept, the exited-and-attached ordering swapped (attached tested before exited), the missing target dropped; in `team status` the conflict hint for an exited session (`run a2amx kill .. first`), the team-mismatch hint and its state label, the exit code 1 on conflicts, a generic `a2amx:` stderr line added for a conflict, the running note being the session id, the `(not ready: ..)` marker. For each the tester names the killing test and says whether only the new split tests kill it. The tester also reports mutants the spec does not name.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna with its advisor.

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: splitting the reset test would repeat the four-element expected vector in two functions, a likely new Code Duplication row the draft did not plan for | `scenario_targets(c)` literal builder added to the spec before lock; scan confirmed no new row |
| draft review | consultant | F2: claim 5 said no other file calls `team::reset_targets`; `src/commands/team.rs:847` does | claim reworded to "no other test" |
| draft review | consultant | F3: the import placement was ambiguous | module-level import specified |
| lock | architect | my lock edit left one stale sentence about the function-local import after F3 | sentence removed at acceptance (the developer noticed it and followed the module-level directive) |
| tester pass | tester | survivor: matching the `except` list by prefix survives; the fixture's unmatched exclusion `unselected` is a prefix of no wanted name | gap, ledger row (not a delivery or security path) |
| tester pass | tester | two first-batch mutant regexes were no-ops and reported "survived"; the tester caught it, discarded them and reran with cmp assertions | none needed, recorded as a process catch |

Times: not measured for this spec.

Mutants: 8 reset and 7 status mutants plus 2 extra, 16 killed, 1 survivor. Every kill is also a kill of the pre-split monolith, so the split pins no new behavior, which the spec does not claim; it separates three reset behaviors and two conflict behaviors so a failure names the broken one.

CodeScene: 375 to 371 (two Large Methods and two Code Duplication rows cleared; nothing added). Tags: all `engineering` (three scenarios in one test, two independent daemon scenarios in one test, one repeated 17-line agent starter). Tests 169 to 172.
