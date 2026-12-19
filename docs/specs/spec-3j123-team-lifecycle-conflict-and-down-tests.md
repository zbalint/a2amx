# Spec 3j123: the team conflict, missing-name and spawn-failure output pins are four named tests

## 0. Status

LOCKED. Context `a2amx-team-lifecycle-3j123-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a363a10` (spec 3j122).

Scope (may edit): `tests/team/lifecycle.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, `tests/common/`, `tests/team/main.rs`, every other test file, and every other test in `lifecycle.rs`.

Public test seams, unchanged: the `a2amx` binary (`team up --detach`, `team down`, `team status`) through `run_binary`, `common::start_daemon`, `common::eventually`. Behavior-preserving test refactor: every file text, argument vector and asserted string is kept, with the one expected-value change stated in 2.4. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j122/findings.tsv` (371 findings), in `tests/team/lifecycle.rs`: Large Method at 480 (86 lines) and Large Assertion Blocks at 480 (the same function). `team_up_and_down_characterize_exact_conflict_abort_and_missing_outputs` is four independent scenarios on one daemon, joined by "and": (1) `team up` over an exited member prints the exact two-line conflict stderr; (2) `team down no-such` prints `no session no-such`, exits 0 and prints the hint on stderr; (3) `team down --file` naming a member that does not exist prints `no session demo-ghost` and no hint; (4) `team up` over a team whose second session cannot be spawned prints the first as started and the exact `failed abort-two: ..` line on stderr. Only (1) needs state from earlier in the test (an exited `alpha`); (2) to (4) read no earlier state except the session counter in (4) (see 2.4).

Target: four named tests, each starting its own daemon. The Large Assertion Blocks rows at 166, 218 and 576 are not in this spec: they are different tests with one long assertion run each, and a split would pin nothing new (a possible false-positive row later; not promised).

Alternatives rejected: sharing one fixture or a "start daemon and write team file" helper between the four (they write different files at different paths; the shared part is one `start_daemon` line); folding the two `team down` scenarios into one test (they pin opposite hint behavior: hint for a named argument, no hint for a team file; two names make a failure point at the broken one); keeping the hand-rolled wait loop (see 2.2).

## 2. Target shape

All in `tests/team/lifecycle.rs`; the old test is replaced by four, in this order, each starting with `let (dir, _daemon) = common::start_daemon().await;`:

1. `team_up_over_an_exited_member_prints_the_exact_conflict_stderr`: the old setup (`config/team.toml` with team `demo`, session `alpha` running `true`), `team up --detach --file`, the wait for `exited`, the second `team up --detach --file` and its two assertions (failure, exact stderr `session demo-alpha has exited (s1); run a2amx kill demo-alpha first\na2amx: team has session conflicts\n`).
2. `team_down_with_a_missing_explicit_name_prints_the_hint_and_exits_zero`: the old `team down no-such` block (success, stdout `no session no-such\n`, stderr the hint line).
3. `team_down_with_a_file_naming_a_missing_member_prints_no_hint`: the old `missing-member.toml` block (file text, `team down --file`, success, stdout `no session demo-ghost\n`, empty stderr).
4. `team_up_spawn_failure_prints_the_started_session_and_the_exact_failed_line`: the old `abort.toml` block (first session `one` starts, `two` cannot be spawned; failure, stdout, exact stderr including the OS error text).

2.2 The wait in test 1 changes from the hand-written loop (`waited < 50`, 50 ms sleeps) to `common::eventually(|| async { .. })` over the same `team status --file` call and the same `contains("exited")` check, returning `Some(())` when it holds, like the exited waits in `exited_conflicts_prevent_every_spawn_and_down_removes_exited_sessions` (line 218) and `status_reports_an_exited_session_as_a_conflict_to_kill`. The deadline becomes 10 s instead of 2.5 s; a hang fails the same way (a panic with a message). No import changes: `Duration` comes from `tests/team/main.rs` through `use super::*` and is still used at `lifecycle.rs:432`; `tokio::time::sleep` is a full path used only in the removed loop.
2.3 Nothing is shared between the four tests; no new helper. `file`, `file_arg` stay local to test 1; the other three build their own file paths as the old code did.
2.4 One expected value changes, and only because the state changes: in test 4 the started line is `started abort-one s1\n` (the old text had `s2` because `alpha` already held `s1` in the shared daemon). The session ids in tests 1 to 3 do not change (test 1 keeps `(s1)`).
2.5 No assertion is removed, weakened or merged; no `#[allow]`, `NOSONAR` or `nosemgrep` is added. Test count in `lifecycle.rs` 15 to 18; `tests/team` 172 to 175.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at 480 (86), Large Assertion Blocks at 480 | `findings.tsv` | probed |
| 2 | scenarios (2), (3), (4) read no state from (1) except that (4)'s first started session is numbered after `alpha` (`s2`); (2) and (3) name no session that exists in the daemon, so their output does not depend on `alpha`; a fresh daemon root already has `config/` (three other tests write `config/team.toml` right after `start_daemon`) | `lifecycle.rs:480-575` | read |
| 3 | `first_spawn_failure_keeps_started_sessions_and_stops_the_team` (279) pins only `contains("failed local-broken:")`; test 4 pins the exact OS error text, so it is not a duplicate | `lifecycle.rs:279-312` | read |
| 4 | `common::eventually` polls with `yield_now` for 10 s and panics `condition becomes true` | `tests/common/mod.rs:397-412` | read |
| 5 | no test or source names the old test; the only `docs/` hit is the historical review record of `spec-3gu-commands-team-function-health.md` (line 61), which stays unedited | `rg -n` over `docs tests src` | probed |
| 6 | `lifecycle.rs` has 15 tests, `tests/team` lists 172 | `rg -c`, `-- --list` | probed |
| 7 | `docs/verification-debt.md` has no row for `lifecycle.rs` | `rg` | probed |

## 4. Out of scope

The Large Assertion Blocks rows at 166, 218 and 576; the Low Cohesion row; every other test in the file; `team_file_lookup.rs` and the rest of `tests/team`.

## 5. Acceptance

- `cargo test --test team` passes twice (172 to 175); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn team_up_and_down_characterize" tests` matches nothing (the old name also occurs in the review record of `spec-3gu`, which is history and is not edited).
- Every file text, argument vector and asserted string of the old test is present in the new ones (architect compares from `git diff -U0`); the only changed expected value is 2.4.
- Whole-tree scan against `target/scratch/cand-3j122`: the Large Method row at 480 cleared and nothing added; the Large Assertion Blocks row may stay (not promised).
- Tester mutation pass in a scratch snapshot, hand mutants in `src/` only (no `cargo-mutants` bulk run): the exited-member conflict line, its `a2amx: team has session conflicts` closing line, the `no session` line, the team-down hint text, the hint printed for a team file (must fail test 3), the hint dropped for a named argument (must fail test 2), the `failed NAME:` prefix, the `started` line, the exit code on abort; plus mutants the spec does not name. The tester names the killing test for each. A daemon-startup timeout in a rerun-alone is the known ~10 s flake under load: record it, not a failure.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna with its advisor.

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: claim 5 and the rg acceptance were false: the review record of `spec-3gu` names the old test, so the acceptance grep over `docs` could not pass | acceptance narrowed to `fn <name>` over `tests`, claim corrected (a recalled "nowhere in docs" claim, not probed across review records) |
| draft review | consultant | F2: the `Duration` import wording named an import `lifecycle.rs` does not have (it comes from `main.rs`) | reworded: no import changes |
| draft review | consultant | F3: claim 2 garbled for scenarios (2) and (3) | reworded, fresh-daemon `config/` fact added |
| tester pass | tester | first mutation script had four unapplied patterns and one false verification token, reported as survivors/kills | tester caught it, discarded them, reran with cmp/diff checks (process catch) |

Times: not measured for this spec.

Mutants: 11 required plus 2 extra and the wait-timeout probe, all killed, no survivors. Every kill would also have killed the old combined test (the split pins no new behavior, as the spec says); the hint-for-a-file mutant fails test 3 only and the dropped-hint mutant fails test 2 only, so the split makes a failure name its scenario. The converted wait fails in 10.3 s with `condition becomes true` instead of hanging.

CodeScene: 371 to 370 (Large Method at 480 cleared; the Large Assertion Blocks row there is not promised and the scan did not list it as changed). Tags: `engineering` (four independent scenarios named by behavior; the hand-written wait duplicated `common::eventually`). Tests 172 to 175.
