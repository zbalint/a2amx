# Spec 3j104: confine plan-basics tests name their plan helpers and split the two long tests

## 0. Status

LOCKED. Context `a2amx-confine-plan-basics-tests-3j104-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a584f76` (spec 3j103 pushed).

Scope (may edit): `tests/confine/plan_basics.rs` only. Does not touch: `tests/confine/main.rs` (the `Fixture`), the other `tests/confine/*.rs`, `tests/common/`, `src/`, `docs/`.

## 1. Why

`tests/confine/plan_basics.rs` (339 lines, 7 tests, module `plan_basics` of the `confine` test crate) has seven CodeScene findings in `target/scratch/base-3j103/findings.tsv`: Large Method at L70 (76 lines, `plan_refuses_relative_operator_entries`) with Bumpy Road Ahead (bumps = 2) at the same line, Large Method at L149 (79 lines, `plan_reports_unresolved_operator_paths`), and Large Assertion Blocks at L4, L149, L233 and L283. The two long tests check several unrelated rules in one body, and repeat two shapes: `confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host())` (13 `confine::plan(` calls in the file) and the four-line `match .. { Ok(_) => panic!(..), Err(error) => error }` (4 occurrences, L96, L117, L136, L221).

Alternatives rejected: a shared helper in `tests/confine/main.rs` (other files in the module have their own `Ok(_) => panic!` shapes with other messages; out of scope, a later spec can promote the helper); a table for the unresolved-path cases (each case has its own setup: a missing path, a mode-0 directory restored afterwards, defaults, a missing team file, a missing cwd); touching the exact-contract assertion blocks at L4, L233 and L283 (one literal expectation per line is the test; CodeScene's Large Assertion Blocks stays there on merit, as in specs 3j70 and 3j101).

## 2. Target shape

File-local, at the top of `tests/confine/plan_basics.rs` after `use super::*;`:

- `fn plan_ok(fixture: &Fixture, request: ConfineRequest, what: &str) -> confine::Plan`: `confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host()).expect(what)`. It fixes the harness, the cwd and the host, and takes the request by value; used by `plan_skips_missing_and_unhides_existing_home_secrets_read_only` (L25), `run_dbus_default_hide_is_not_skipped_when_missing` (both plans), `skipped_paths_are_sorted` (L319) and the split unresolved tests (missing write, defaults, missing team file); `plan_keeps_missing_harness_data_persistent_by_default` keeps its raw call (it plans with `Harness::Claude`), and the permission-denied hide plan keeps the raw `Result` because the directory mode is restored before `expect`.
- `fn assert_one_unresolved(plan: &confine::Plan, option: &str, path: &Path, reason: &str)`: the four asserts of L165-168 and L193-196 (`unresolved.len() == 1`, then `option`, `path`, `reason`); used by the missing-write and permission-denied tests (the two blocks are identical but for the values).
- `fn plan_error(fixture: &Fixture, request: ConfineRequest, what: &str) -> anyhow::Error`: the same call, `.err().expect(what)` (`Plan` has no `Debug`, so `expect_err` would not compile; `Option::expect` needs no bound); used at L96, L117 and L136; the callers pass `&format!("{option} relative entry must be rejected")`, `&format!("wire syntax entry {entry:?} must be rejected")` and `"relative team file must be rejected"` (the messages stay format strings). L221 (a missing cwd) keeps its own match: it passes another cwd, so it is not the helper's shape.

Tests (names, assertions, literals and the order of steps inside each test are unchanged unless listed):

- `plan_refuses_relative_operator_entries` keeps the `cases` loop (write, hide, unhide; its `error` comes from `plan_error`) and the relative team-file check; the `$HOME/x` and `~bob/x` loop moves to a new test `plan_refuses_environment_and_other_user_write_entries` (same two entries, same exact messages through `plan_error`).
- `plan_reports_unresolved_operator_paths` is replaced by four tests: `plan_reports_a_missing_operator_write_as_unresolved` (L154-168), `plan_reports_a_permission_denied_operator_hide_as_unresolved` (L170-196: keeps the mode-0 directory, the restore to 0o755 before `expect`, and the `geteuid().is_root()` early return, which now guards only this test), `plan_leaves_defaults_and_a_missing_team_file_out_of_unresolved` (L198-218), and `plan_refuses_a_missing_cwd_without_an_unresolved_note` (L220-230). Declared change: the root guard no longer skips the three tests that do not depend on file permissions.
- The other five tests keep their bodies, using `plan_ok` where it applies.

Test count: 7 attributes become 11 (5 unchanged, one split into two, one into four); `cargo test --test confine -- --list` lists 7 `plan_basics` entries today and 11 after.

## 3. Out of scope

`tests/confine/main.rs`, other confine test files, the exact literals in `check_entry_syntax_accepts_and_rejects` and the other assertion blocks, any new case, `src/confine`. The Large Assertion Blocks at L4, L233 and L283 are expected to stay, and L149's two blocks are removed by `assert_one_unresolved`: base has 4 rows, the candidate should have 3. Disposition on merit in the review record; a count above 4, or any added row, is a finding for the architect (CodeScene `compare` lists every row of a rule whose count grew).

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo test --test confine -- --list | rg -c plan_basics` is 11 and all pass; the same run before the change lists 7.
- Staged `scripts/codescene-count.sh scan --out target/scratch/cand-3j104 --index` (stage the file, remove the output directory first, `git reset -q` after), then `compare target/scratch/base-3j103 target/scratch/cand-3j104`: the two Large Methods and the Bumpy Road cleared, nothing added.
- Full `cargo test --no-fail-fast` once.
- Tester pass: diff read against this spec; mutants in a scratch snapshot on `src/confine/` (path checks: the absolute-path check, the `$HOME` and `~user` messages, the unresolved-path `reason` strings `"not found"` and `"permission denied"`, the unresolved `option` names, the `skipped_paths` sorting, the default-hide of `/run/dbus`), each also run against the base test file; mutants are isolated (pure planning, no re-exec), with `timeout` and `pgrep -c -x a2amx` as usual; the permission-denied test needs a non-root user (the tester states its uid).

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 339 lines, 7 `#[test]`, 4 `Ok(_) => panic`, 13 `confine::plan(` | `tests/confine/plan_basics.rs` | probed with `rg -c` |
| findings: Large Method L70 (76) and L149 (79), Bumpy Road L70 (2), Large Assertion Blocks L4, L149, L233, L283 | `target/scratch/base-3j103/findings.tsv` | probed |
| `pub fn plan(request: &ConfineRequest, harness: Harness, cwd: &Path, host: &Host) -> Result<Plan>` | `src/confine/builder.rs` L52 | read |
| `Fixture { _root, home, state, runtime, cwd, empty }`, `host()`; `mod plan_basics;` | `tests/confine/main.rs` L25-66, L231 | read |
| 7 `plan_basics` entries listed today | `cargo test --test confine -- --list` | probed |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: `tests/confine/plan_basics.rs` 339 to 340 lines (three helpers added, the two long tests split), 7 tests became 11. CodeScene 460 to 457: both Large Methods and the Bumpy Road cleared, nothing new. Large Assertion Blocks stays at 4 rows (L7, L21, L244, L294; advisory file score 9.38): the two identical four-assert blocks of the old unresolved test became the one block in `assert_one_unresolved` (L21), and L7, L244, L294 are exact-contract blocks. Disposition on merit: kept; the block is the contract (one assertion per field of an unresolved entry). The `compare` "added" list shows the four rows at their new line numbers; the row count is unchanged.

Time: developer about 20 min (including a full `cargo test --no-fail-fast`, 2223 passed); tester about 25 min.

Mutants: developer 1 (`"not found"` reason, killed by two tests). Tester 10, all isolated and all killed on the candidate and the base with no lost pin: M1 `"not found"` reason, M2 `"permission denied"` mapping, M3 unresolved option name, M4 absolute-path check removed, M5 `$HOME` message text, M6 `skipped_paths` sort removed, M7 `/run/dbus` default hide removed (the host has `/run/dbus`: the existing-source branch ran), M8 missing team file recorded as unresolved, M9 `no_default_hides` return removed, M10 missing-cwd context label. Architect 1: `add_unique(&mut self.skipped, ..)` removed from the unresolved branch of `src/confine/builder.rs`, killed by `plan_skips_missing_and_unhides_existing_home_secrets_read_only`, `skipped_paths_are_sorted` and `limits_and_hides::a_list_of_exactly_64_entries_is_accepted`; file restored by sha256.

Architect full run: rc 0, 75 suites.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: the test count was wrong (7 - 2 + 2 + 4 is 11, the draft said 10), so a correct implementation would fail its own acceptance | corrected to 11 in section 2 and acceptance (architect arithmetic miss) |
| Draft review | consultant | HIGH: splitting L149's two assertion blocks into two tests would raise the Large Assertion Blocks row count and list every row as added | `assert_one_unresolved` replaces the two identical blocks; acceptance states the expected rows |
| Draft review | consultant | MEDIUM: "tests 1, 7 and 8" cannot be mapped (there is no test 8); the Claude-harness test keeps its raw call | tests named, the exception stated |
| Draft review | consultant | LOW: `.err().expect(what)` matches `plan_ok`; the messages stay format strings | folded in |
| Tester pass | tester | the first M3 (a compile-only edit) and the first M7 (non-discriminating) were invalid | discarded and rerun |

Change tags: `plan_ok`, `plan_error`, `assert_one_unresolved` and the splits are `engineering` (one rule per test, the repeated plan call and the repeated four-assert block named once). No cs-driven change.
