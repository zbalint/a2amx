# Spec 3j86: grant tests become a directory target with one module per concern, the 297-line row table and the long exposure and detection tests split by behavior

## 0. Status

LOCKED. Context `a2amx-grant-tests-3j86-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `a43a8f0`. Test-only, behaviour-preserving.

Scope (may be edited): delete `tests/grant.rs`; create `tests/grant/{main,denial_help,accepted_grants,escapes,rows,validation,render_list}.rs`.
Does not touch: `src/`, other tests, other docs.

## 1. Why

`tests/grant.rs` is 978 lines with 8 CodeScene findings (base `target/scratch/base-3j85`): Large Method `grant_table_has_expected_rows` (297 lines), `grant_rows_have_exact_exposure_text` (95), `render_list_has_every_grant_and_instruction` (83), `grant_detection_and_creation_invariants_hold` (77); four Large Assertion Blocks (L13, L194, L250, L549); Low Cohesion at file level. The file mixes seven concerns: denial help text, the accepted-grants file format, escape and consent text, the grant table rows, name validation and team-file rules, and the rendered list. The long tests each pin several independent facts under one name.

Rules kept from earlier specs: exact-byte worked examples stay literals (no folding into computed text); a table test is split by what its rows share, not by line count; a fixture exists only for two or more callers.

Alternatives rejected: keeping each family's expected rows as a local table or tuple inside its test (rustfmt gives a 9-line row either way, so three of the four tests would stay Large Methods); folding the exposure texts into a loop that builds them from the row (the test would recompute the text under test).

## 2. Target shape

`git mv tests/grant.rs tests/grant/main.rs`, `#[path = "../common/mod.rs"] mod common;` (precedent `tests/confine/main.rs`). Imports: main imports only what its own items use; each child adds its own `use` lines; `use super::*;` only where a child uses something from main.

2.1 `main.rs`: `mod` lines only plus nothing shared unless a helper has two users (decided by the developer's recount; the draft expects none).
2.2 `denial_help.rs`: `denial_help_renders_a_typical_confined_session` and `denial_help_respects_custom_hides_and_grants`. Shared fixture (2 callers): `default_hides() -> Vec<String>` (the four paths written in both tests) and `present_paths() -> BTreeSet<String>` (the same four). `ConfineInfo` literals stay at their sites (they differ per test).
2.3 `accepted_grants.rs`: the four accepted-grants tests unchanged (`accepted_grants_round_trip_and_drop_unknown_names`, `accepted_grants_validate_shape_and_absolute_keys`, `accepted_grants_round_trip_keys_with_toml_delimiters`, `empty_project_grants_are_not_rendered`).
2.4 `rows.rs`: `grant_table_has_expected_rows` becomes four tests, one per contiguous slice of `grant::all()` (indexes 0-6 container runtimes, 7-10 harness-config, gh, git-credentials, ssh, 11-18 the eight toolchain rows cargo to sonar, 19 to the end cloud logins, token files, cache and huggingface-token). The expected rows are module-level `const` tables of a named `struct ExpectedRow { name: &'static str, sockets: &'static [&'static str], env: &'static [&'static str], unhides: &'static [&'static str], stand_ins: &'static [&'static str], team_default_ok: bool, own_config: bool }` (`Grant`'s own fields have these types, `src/grant.rs` L20-32, so the literals use `&[..]`, not `vec![]`): `RUNTIME_ROWS`, `LOCAL_LOGIN_ROWS`, `TOOLCHAIN_ROWS`, `CLOUD_AND_TOKEN_ROWS`. A const table is data, not a method, and rustfmt puts one field per line in a struct literal, so a local table would not shorten the test. One helper `assert_rows(expected: &[ExpectedRow], rows: &[grant::Grant])` (4 callers) first asserts `expected.len() == rows.len()`, then per pair keeps the base assertions (`name`, `!exposes.is_empty()`, `team_default_ok`, `sockets`, `env`, `unhides`, `stand_ins`, `own_config`). Tests:
 - `container_runtime_rows_have_expected_sockets_and_environment` (`&all()[0..7]`);
 - `local_login_rows_have_expected_files_and_environment` (`&all()[7..11]`);
 - `toolchain_rows_have_expected_directories` (`&all()[11..19]`);
 - `cloud_and_token_rows_have_expected_files_and_environment` (`&all()[19..]`, open-ended so an appended row fails its length check; it replaces the base `all.len() == expected.len()` pin).
 A fifth test `grant_table_lists_every_expected_row_once` asserts `RUNTIME_ROWS.len() + LOCAL_LOGIN_ROWS.len() + TOOLCHAIN_ROWS.len() + CLOUD_AND_TOKEN_ROWS.len() == grant::all().len()` and that the four tables' names, concatenated, equal the `all()` names in order. The developer extracts each family's literals from the base table without edit and proves it by diffing names and values. `new_grant_environment_names_are_in_the_closed_credential_list` moves here unchanged (its `skip(11)` starts at cargo, the first toolchain row). `grant_rows_have_exact_exposure_text` becomes `local_login_and_toolchain_rows_have_exact_exposure_text` (gh to sonar) and `cloud_and_token_rows_have_exact_exposure_text` (aws to huggingface-token), literals verbatim, one `for (name, exposes)` loop each (the base table has no runtime texts). `grant_detection_and_creation_invariants_hold` becomes `detectable_grants_name_their_marker_files_and_create_paths` (the 8-row table loop), `detecting_grants_are_team_default_ok_and_every_grant_creates_only_unhidden_paths` (the loop over `all()`), `credential_grants_create_no_paths` (the 13-name loop).
2.5 `escapes.rs`: `consent_and_escape_lines_include_exposure_details`, `container_runtime_grants_carry_an_escape_text`, `escape_notice_renders_for_a_real_container_grant`. The first (L194-247, one 18-line `Grant` literal pair and four asserts) splits into `consent_lines_include_exposure_and_escape_details`, `consent_question_names_the_project` and `escape_notice_names_session_grant_and_escape_text`; the two-row `rows` literal is a fixture `sample_rows() -> [grant::Grant; 2]` (2 callers: the consent-lines and escape-notice tests; the consent-question test uses no rows).
2.6 `validation.rs`: `grant_validation_rejects_repeats_and_suggests_close_names`, `old_containers_name_reports_the_split_grants`, `team_table_accepts_new_grants_and_rejects_the_rest`; the first splits into `repeated_grants_are_rejected`, `close_typos_get_a_closest_match_suggestion`, `ambiguous_typos_get_no_suggestion`, `distant_names_list_the_grants_without_a_suggestion`. The team-table test's two loops share the same parse call: a fixture `parse_team_with_grant(grant: &str) -> anyhow::Result<Vec<team::TeamSession>>` (`src/team/file.rs` L31) (2 callers) replaces the duplicated `format!` and path.
2.7 `render_list.rs`: `render_list_has_every_grant_and_instruction` splits into `render_list_has_one_line_per_grant_plus_the_instruction` (line counts), `render_list_rows_start_with_name_and_scope` (the per-row loop), `render_list_prints_exact_rows_for_gh_git_credentials_and_ssh` (three exact lines), `render_list_puts_the_docker_escape_line_under_docker`, `render_list_ends_with_the_instruction`; fixture `rendered_lines() -> Vec<String>` and `row_lines(lines: &[String]) -> Vec<&str>` (callers: 5 and 3). Allowed adaptations of an assertion for the owned strings and nothing else: `.last().map(String::as_str)` for `.last().copied()`, `.map(String::as_str)` for `.copied()` on lines. `binary_confine_list_needs_no_home_or_daemon` joins this module.

No assertion text, literal or expected value is edited beyond the adaptations named in 2.7; the new names, the struct, the const tables and the fixtures are the only text added. `tests/grant_help.rs` is a separate target with its own denial-help and accepted-grants tests; it stays apart (a follow-up may merge the two). `main.rs` carries no `#![allow(..)]` unless a fixture needs `expect`.

## 3. Counts and expectations

Base: 18 `#[test]` attributes, 19 listed with the `common` test (probed). New: names listed in section 2; the developer reports the exact list. Expected to clear: the four Large Methods and the Low Cohesion finding, and the Large Assertion Block of the consent test (its asserts are split). Expected to remain (the record says so, no wrapper added): the 14-line exact `denial_help` worked example (L13), the run of asserts in `assert_rows`, and the 4-assert loop in `detectable_grants_name_their_marker_files_and_create_paths`.

## 4. Acceptance

fmt, clippy `-D warnings`, `git diff --cached --check`, `cargo test --test grant` (the name set equals base after the splits are mapped: every base test body's asserts appear exactly once in the new tests; the developer provides a map base test to new tests), full suite, `cs check` on each new file, the staged `codescene-count.sh` scan against `target/scratch/base-3j85`. Mutation (tester): edit `src/grant.rs`: a socket path, an env name, an `exposes` text, `team_default_ok`, `escape`, `detect`/`create` entry, the closest-match threshold, the list renderer's scope column; name the failing new test per mutant; none touches a re-exec path.

## 5. Claims

| Claim | Where | How |
| --- | --- | --- |
| 18 tests (19 listed), 65 lines containing `assert`, row order, family boundaries | `tests/grant.rs` L12-978 | probed (`rg`, `--list`); the consultant recounts every list |
| `skip(11)` at L757 starts at cargo (7 runtimes + harness-config, gh, git-credentials, ssh skipped) | `tests/grant.rs` L757, `src/grant.rs` table order, 30 rows | read (consultant) |
| no other test file uses these fixtures | `rg` over `tests/` | probed |

## Amendment 1 (Sonar duplication gate, after the implementation)

Finding: `scripts/prepush-sonar.sh` failed the gate on the final tree: `new_duplicated_lines_density` 7.7 against a limit of 3. The only duplicated file is `tests/grant/rows.rs` (88 lines in 7 blocks, 14.4%), all inside the four const tables: every row is a 10-line struct literal of the same token shape (`sockets: &[]`, `env: &[]`, `stand_ins: &[]`, `team_default_ok: true`, `own_config: false` repeated), so three consecutive rows match three others. The tables are data; the repeated default fields are the duplication.

Decision: rows state only the fields that differ from the common row, through struct update from one module-level default.
- Add in `tests/grant/rows.rs` after `struct ExpectedRow`: `const TEAM_DEFAULT_ROW: ExpectedRow = ExpectedRow { name: "", sockets: &[], env: &[], unhides: &[], stand_ins: &[], team_default_ok: true, own_config: false };` (probed: struct update from a const inside a const initializer compiles on the pinned toolchain).
- Every row of the four tables is written as `ExpectedRow { name: "..", <only the fields that differ from TEAM_DEFAULT_ROW>, ..TEAM_DEFAULT_ROW }`, fields in the struct's declaration order. A row that equals the default but for its name is one line. A field is omitted only when its value equals the default (`&[]`, `&[]`, `&[]`, `&[]`, `true`, `false`); a `team_default_ok: false` or `own_config: true` row says so.
- Values, names and row order are unchanged: `assert_rows` and the fifth test compare each row against `grant::all()` (and the fifth against the names in order), so a wrong omitted field fails the existing tests. No assertion, helper, test name or other file changes.
- Scope of this amendment: `tests/grant/rows.rs` only (the const tables and the one new const).

Expected effect: the tables shrink from about 300 lines to about 120 and no long run of rows shares one token shape. The judge is the Sonar gate (`scripts/prepush-sonar.sh`), run on the final tree; a hand count is not available before it (the duplicated lines and the new-code denominator come from the scan).

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/grant.rs` (978 lines, 9 findings) became `tests/grant/main.rs` (9 lines) plus `denial_help.rs` (109), `accepted_grants.rs` (79), `escapes.rs` (98), `rows.rs` (608, mostly the const tables), `validation.rs` (99), `render_list.rs` (128); 18 base tests became 34 own tests (35 listed with the `common` test); every assert kept once. CodeScene 550 to 541: all 9 findings of the file cleared (4 Large Assertion Blocks, 4 Large Method, 1 Low Cohesion), none added. Full suite 2178 passed, 0 failed, 3 ignored.

Time: developer about 25 min; tester about 12 min (20 mutants in 245 s, warm; a first invalid setup attempt, discarded).

Mutants (original implementation): tester 20 on `src/grant.rs` and its renderers (sockets, env, stand-in, unhide, exposes, `team_default_ok`, `own_config`, escape removed and added, detect and create entries, closest-match threshold, repeat check, list scope column, instruction line, consent format, denial-help hidden line, last row removed, two rows swapped), all killed, no survivor; developer 4 killed; architect 2 killed (a runtime socket path, an env name).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | a named struct inside each test leaves three of the four row tests Large Methods (rustfmt gives a 9-line row) | module-level `const` tables of `ExpectedRow` (architect miss: the draft assumed a struct shortens a table) |
| Draft review | consultant | the fifth test and the slice bounds lost the base's length pin | open-ended last slice and a length check in `assert_rows` |
| Draft review | consultant | owned-string fixtures change `.last().copied()`; `Result<_, ..>` not valid in a signature; wrong claim labels and caller counts; the CodeScene residue was misstated | folded into the lock |
| Tester pass | tester | first mutation setup invalid (target excluded, log redirect failed before the build) | discarded, rerun, no effect on the result |
| Sonar gate before push | architect (all reviewers missed it) | `new_duplicated_lines_density` 7.7 against 3: the const tables' repeated 10-line struct literals matched each other (`rows.rs` 88 duplicated lines) | Amendment 1 (`98b18d3`): rows state only fields that differ from `TEAM_DEFAULT_ROW`; `rows.rs` 608 to 517 lines; tester recheck: values equal, 8 more mutants killed (291 s) |

Change tags: Amendment 1 is `cs-driven` in origin (the Sonar duplication gate) but also `engineering`: a senior would state a data table's exceptions to a default, not repeat the default 30 times, and it reads shorter. All others `engineering` (const tables for static expected data, one behaviour per test); no `cs-driven` change.
