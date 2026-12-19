# Spec 3j114: confine plan-limit tests and hide tests split into named tests, two themes in two modules

## 0. Status

LOCKED. Context `a2amx-confine-limits-hides-3j114-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a73187e` (spec 3j113 committed and pushed).

Scope (may edit): `tests/confine/main.rs` (the `mod` lines, and the shared `plan_ok` / `plan_error` helpers moved in from `plan_basics.rs`), `tests/confine/plan_basics.rs` (loses those two helpers), `tests/confine/limits_and_hides.rs` (renamed `hides_and_finish_order.rs` with `git mv`), new `tests/confine/plan_limits.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, the other `tests/confine/` modules, `tests/common/`.

Public test seams: `confine::plan`, `confine::default_hide_names` and `Plan::wrap`, unchanged. Behavior-preserving test refactor: every test keeps its inputs and asserted values; only the grouping, the helper use and the test names of the three split tests change. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j113/findings.tsv` (401 findings) has, for `tests/confine/limits_and_hides.rs` (1,101 lines, 17 tests), one Low Cohesion row and three Large Method rows from one cause: three tests pack many independent rules behind one name.

- `default_hide_names_and_sources_match_the_literal_sets` (line 180, 190 lines): four literal name lists (generic, claude, codex, agy) and one canonical-path loop.
- `limit_and_validation_precedence_is_exact` (line 593, 229 lines): 20 assertions (13 `assert_eq!`, 4 on host directories, 3 on the cwd) on the order of validation errors, each its own rule, one `err` closure.
- `implicit_writes_hidden_finish_order_and_sorted_outputs` (line 829, 156 lines): the hidden-cwd and hidden-git-dir error, three grant-conflict errors, and the sorted-output check.

The file also holds two themes under one name (`limits_and_hides`): what a plan refuses (entry counts, byte caps, error order) and what it hides and in which order it finishes. A reader looking for the 64-entry rule and one looking for the default hide set open the same 1,100 lines.

Alternatives rejected: a table of `(request, expected)` pairs for the precedence test (the assertions differ in harness, host and cwd as well as in the request, so a table needs a row type that hides what each case varies; named tests say it); one shared literal for the four hide lists (the lists are the contract and order matters: a shared prefix constant plus a literal tail per harness is the middle way chosen in section 2.4); splitting the file only to get it under 1,000 lines (the split here follows the two themes, the line count follows).

## 2. Target shape

1. `tests/confine/main.rs` owns `plan_ok(fixture, request, what) -> confine::Plan` and `plan_error(fixture, request, what) -> anyhow::Error`, moved verbatim from `plan_basics.rs:3` and `:14` and plain private `fn`s there, which every child module sees (as `bwrap_path_dir` is); `plan_basics.rs` loses its two copies and keeps calling them. Both plan with `Harness::Generic` and `fixture.cwd`; the tests that need another harness, host or cwd call `confine::plan` and use `.err().expect(..)` as `plan_error` does.
2. New `plan_limits.rs` (`mod plan_limits;` in `main.rs`) holds what a plan refuses. Moved unchanged from `limits_and_hides.rs`: `write_limit_error_precedes_hide_limit_error`, `a_list_of_exactly_64_entries_is_accepted`, `hide_limit_error_precedes_unhide_limit_error`, `write_error_precedes_bad_unhide_error`, `path_lists_and_argv_sizes_are_capped`, `total_argv_size_checks_sum_arguments_below_per_argument_cap`. The function `limit_and_validation_precedence_is_exact` is replaced by the five tests of item 3.
3. The replacement of `limit_and_validation_precedence_is_exact`, in `plan_limits.rs`, every assertion kept with its literal request and expected text (`plan_error(..).to_string()` replaces the `err` closure; every assertion uses `Harness::Generic`; the four with a modified host (bad home, bad root, bad runtime directory) and the two with another cwd (missing, a file) call `confine::plan` directly with that host or cwd):
   - `list_limits_are_reported_in_order_write_hide_unhide_grants_keep_env`: the five `has more than 64 entries` assertions (write, hide, unhide, grants, keep_env), in that order.
   - `keep_env_errors_report_the_first_offender_in_list_order`: the three `keep_env` assertions (`NOT_A_CRED` with a relative write present, repeated `GITHUB_TOKEN`, `NOT_A_CRED` before a repeat).
   - `entry_syntax_errors_precede_each_later_list_and_the_team_file_limit`: the five assertions on relative write, `$HOME` hide, `$HOME` unhide with an over-long team file, over-long team file, relative team file with an unknown grant.
   - `unknown_grants_are_reported_before_host_directory_checks_and_each_host_directory_is_checked`: the bad-home, bad-root and bad-runtime host assertions, with the grant-first one.
   - `cwd_checks_precede_the_empty_file_check`: the non-empty `confine-empty` file is written first, then the empty-file assertion, then the missing-cwd and file-cwd assertions, all in this one test: the two cwd assertions pass only because the cwd check runs before the empty-file check, so the non-empty write must stay before them and must not move to a test of its own.
   Each new test starts from `Fixture::new()` itself; the `over` list (65 entries) is a local in `list_limits_are_reported_in_order_write_hide_unhide_grants_keep_env`, its only user (the fifth assertion builds its own `keep_env` list).
4. `limits_and_hides.rs` is renamed `hides_and_finish_order.rs` (`mod` line updated). It keeps `unhide_removes_default_hidden_paths`, `other_harness_credentials_are_default_hidden`, `git_config_worktree_is_protected_inside_writable_common_dir`, `mandatory_hides_remain_when_default_hides_are_disabled`, `omp_exposes_only_state_omp_on_top_of_mandatory_state_hide`, `readonly_retain_precedes_grant_conflict_check`, `readonly_sort_orders_multiple_entries_and_absent_team_file_leaves_skipped_empty`, `implicit_write_inside_container_socket_names_both_default_and_container_hide`, and replaces the two Large Methods:
   - `default_hide_names_and_sources_match_the_literal_sets` becomes `default_hide_names_generic`, `default_hide_names_claude`, `default_hide_names_codex`, `default_hide_names_agy` (each asserts `confine::default_hide_names(<harness>)` equals its literal list and its length, 33, 32, 32, 31) and `default_hidden_paths_hide_the_other_harnesses_credentials` (the canonical-path loop over Claude, Generic and Codex). The four lists share the first 28 entries (`~/.ssh` to `~/.claude/ide`) as `const HIDE_NAMES_COMMON: [&str; 28]`; each test appends its own literal tail with `[HIDE_NAMES_COMMON.as_slice(), tail.as_slice()].concat()` and maps to `String`. The agy list is a literal tail too (`~/.claude/.credentials.json`, `~/.codex/auth.json`, `/run/dbus`), no longer computed by filtering the generic list.
   - `implicit_writes_hidden_finish_order_and_sorted_outputs` becomes `hidden_working_directory_and_git_directory_errors_name_both_and_explicit_writes_suppress_them`, `grant_conflicts_are_reported_before_hidden_implicit_writes` (the three `conflicts with the hide / unhide of` assertions; it builds the same `sub_cwd` under `~/.aws`, the same `~/.ssh/git-common` directory with `objects/` and `HEAD`, the gitfile in `sub_cwd` that points to it and `~/.claude`, because the hidden git directory is what makes the conflict error observably come first: `finish()` runs the grant-conflict check before the implicit-write check, `builder.rs:486-487`) and `plan_outputs_are_sorted_and_effective_grants_have_no_duplicates` (the sorted-lists and unresolved-key check; it creates `~/.claude` as the old test had, so the lists it sorts hold the same entries). Each builds its own fixture and the pieces it uses.
5. No assertion is removed, weakened or merged. The expected texts and the literal lists are copied, not recomputed. No `#[allow]`, `NOSONAR` or `nosemgrep` is added.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | `plan_ok` and `plan_error` are private to `plan_basics.rs` and used only there (3 calls of `plan_error`, 8 of `plan_ok`) | `plan_basics.rs:3,14`; `rg -n "plan_error|plan_ok" tests/confine` | probed |
| 2 | `limits_and_hides` is declared once and referenced only in that `mod` line and in older specs | `main.rs:203`; `rg -n limits_and_hides --glob '!target' .` | probed |
| 3 | the file has 17 tests and 1,101 lines; the three Large Methods start at lines 180, 593, 829 | `rg -c '^#\[test\]'`, `wc -l`, scan rows | probed |
| 4 | the generic hide list has 33 entries, claude 32, codex 32, agy 31 (generic minus the two antigravity entries) and their first 28 entries are the same | `limits_and_hides.rs:181-331` | read |
| 5 | `Fixture` has `_root`, `home`, `state`, `runtime`, `cwd`, `empty` and `host()` | `main.rs:25-67` | read |
| 6 | this refactor does not touch `src/`; the plan errors asserted come from `src/confine/builder.rs` and `src/grant.rs` | assertions in the file | read |

## 4. Out of scope

`git_dirs_and_roots.rs`, `grants_runtime.rs`, `notices_and_preflight.rs`, `plan_basics.rs` assertion blocks, `harnesses/wrap.rs` (later specs); the `Ok(_) => panic!` sites outside this file (23 of the 33 in `tests/confine`); a bug found in the plan code (backlog).

## 5. Acceptance

- `cargo test --test confine` passes twice with the same test count plus the net new tests (17 tests become 17 - 3 + 5 + 5 + 3 = 27: `plan_limits.rs` 11, `hides_and_finish_order.rs` 16; the developer states the count before and after); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn limit_and_validation_precedence_is_exact|fn default_hide_names_and_sources_match|fn implicit_writes_hidden_finish_order" tests` finds nothing; `rg -n "mod limits_and_hides" tests` finds nothing; `rg -n "fn plan_error|fn plan_ok" tests/confine` shows exactly two hits, both in `main.rs`.
- Every expected value in the old file is present in the new files: the architect compares the strings inside `assert_eq!`, `contains`, `starts_with` and assertion messages from `git diff -U0`; the hide lists are compared element for element (each concatenated list equals the old literal list); the `err` closure's and `plan_error`'s panic and `expect` texts are the only allowed differences.
- Whole-tree scan compared with `target/scratch/cand-3j113`: the Low Cohesion row and the three Large Method rows of the old file cleared, nothing added (architect runs it).
- Tester mutation pass (scratch snapshot): swap the check order of two list limits in `src/confine`; drop one name from `default_hide_names(Harness::Agy)`; swap two names in one harness list; reorder the finish-order errors; remove the sort of `plan.skipped`; allow 65 `keep_env` entries; and any the spec does not name.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini Helium (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0 before assignment; two amendments by fix request after the first scans (below). Fix rounds: 2.

Result: `limits_and_hides.rs` (1,101 lines, 17 tests) is now `plan_limits.rs` (12 tests, 554 lines) and `hides_and_finish_order.rs` (14 tests, 628 lines); `plan_ok` and `plan_error` live in `main.rs`; confine tests 254 to 263. Whole-tree scan 401 to 399: the three Large Method rows and the old Low Cohesion row cleared, two Low Cohesion rows added (false-positive row 23 in `docs/cs-false-positive-candidates.md`). No suppressions. Final shape differs from sections 2.3 and 2.4 in two places, both architect amendments: the list-limit test is two tests (`path_list_limits_are_reported_in_order_write_hide_unhide`, `grants_and_keep_env_limits_are_reported_in_order`), the grant-conflict test is two (`harness_config_conflicts_are_reported_before_hidden_implicit_writes`, `grant_hide_conflict_is_reported_before_hidden_implicit_writes`) over a shared `hidden_git_cwd` fixture helper, and the four hide-list tests are one looped test, `default_hide_names_are_the_literal_list_for_each_harness`.

Time: consultant about 6 min; developer 3 rounds about 20 min; tester about 25 min.

Mutants (tester, scratch snapshot, ten, each ran a named test): all killed (list-limit order, keep_env limit 65, Agy name dropped, harness-list order, antigravity added to Agy, finish-order swap, empty-file before cwd, `skipped` sort removed, `keep_env` sort removed, readonly retain removed). No survivors. The tester's first harness had no-op substitutions and was not credited; it reran with non-empty diffs.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: the test name `cwd_checks_follow_the_empty_file_check` inverted the order the assertions pin (cwd checks run first); a developer giving the empty-file assertion its own test would have kept both passing and silently dropped the order pin | renamed `cwd_checks_precede_the_empty_file_check`; the spec says the non-empty write stays before the cwd assertions in one test |
| Draft review | consultant | HIGH: the grant-conflict test needs the hidden git directory and gitfile, the state that makes conflict-before-implicit-write observable; the draft omitted them | named in 2.4 |
| Draft review | consultant | MEDIUM: the literal-multiset acceptance cannot pass (hide lists shrink from 99 to 44 literals; panic texts disappear) | acceptance compares expected values and the lists element for element |
| Draft review | consultant | LOW: 21 assertions, there are 20; "two Harness variants" wrong; single-caller `over_limit_list`; sorted-outputs test would lose `~/.claude`; "other 33" panic sites | all fixed in the spec |
| Architect review | architect | the first implementation scanned at 405 (+4): four default-hide tests and two Large Methods the split created | fix round 1 (helper, shared fixture, split) |
| Architect review | architect | round 1 still scanned 402: three Code Duplication rows on the near-identical per-harness tests | fix round 2: one looped test |
| Tester pass | tester | split shape differs from 2.3 (twelve instead of eleven tests in `plan_limits.rs`) | adjudicated as intentional, recorded here |

Change tags: the split by theme, the shared `plan_ok`/`plan_error` and the named tests are `engineering`. The shared `hidden_git_cwd` helper removes a real duplicate setup (`engineering`). The looped hide-list test and the split of the list-limit test were made to clear Code Duplication and Large Method rows and read about as well as before (`cs-driven`, accepted: a table of four literal lists in one named test is the contract in one place; the two list-limit tests each name one rule).
