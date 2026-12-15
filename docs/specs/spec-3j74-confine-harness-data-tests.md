# Spec 3j74: confine harness tests split by what they pin, the five Large Methods become named tests, repeated setup shapes get names

## 0. Status

LOCKED. Context id `a2amx-confine-harness-tests-3j74-2026-12-15`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `4db7cc4`. Test-only (no `src/` change).

Scope (may be edited): `tests/confine/harnesses.rs` (becomes the parent of four child modules and holds their shared helpers) and the new `tests/confine/harnesses/plan.rs`, `tests/confine/harnesses/setup.rs`, `tests/confine/harnesses/validation.rs`, `tests/confine/harnesses/wrap.rs`.
Does not touch: `src/`, `tests/confine/main.rs` (the `mod harnesses;` line and the shared `Fixture` stay), every other file under `tests/confine/` (including `harness_config.rs` and `harness_prepare.rs`), `tests/common/`, `docs/` (the architect updates `docs/cs-false-positive-candidates.md` and `docs/verification-debt.md` at acceptance), `Cargo.toml`, CodeScene config.

## 1. Why

CodeScene findings at `4db7cc4` (baseline `target/scratch/base-3j73`) in `tests/confine/harnesses.rs` (1,392 lines, 23 tests; the goal is no file over 1,000): Low Cohesion (line 1); Large Method at lines 4 (120), 127 (246), 669 (184), 865 (72) and 945 (138); Code Duplication at 376, 473, 1231, 1301, 1363, 1379; Large Assertion Blocks at 4 (two), 400 and 1096.

Read in the file:
- Five of the 23 tests hold several unrelated behaviors behind one name: the first (Codex write and unhide guards, then four Generic plan refusals), the second (the exact Codex argv, the socket-dir binds, the identity-bind order, the writable home), `harness_data_writable_and_skipped_lists_are_exact_per_harness` (one plan per harness: Claude, OMP, OMP without `stats.db`, Agy, Generic, Codex), `harness_data_mounts_skip_missing_or_non_dir_root_and_refuse_dangling_dir_link` (four plans) and `harness_data_validation_checks_claude_home_file_and_check_order` (six refusals).
- Four more tests carry two or three behaviors each (`symlinked_harness_data_paths_are_refused_before_setup`, `ensure_data_dirs_and_files_pin_errors_and_permissions`, `codex_ignores_symlinked_root_and_claude_allows_home_file_link_and_explicit_write_hits_state_guard`, and `omp_sidecars_cover_existing_agent_and_stats_databases_only` ends with a Claude and a Generic case).
- The 23 tests pin four different things: the argv Codex and Agy launch with, what each harness's plan opens for writing or skips, which paths the plan and the guards refuse and in which order, and what `ensure_data_dirs` and `ensure_data_files` create or refuse before launch. Those are the four modules (split by concern, not by harness).
- The same shapes repeat. `confine::plan(&request, harness, &fixture.cwd, &fixture.host())` is written 37 times (four lines each; 36 pass `fixture.cwd`). `std::fs::canonicalize(..).expect("..")` and `.to_string_lossy().into_owned()` repeat the same way. The mode check `metadata(..).permissions().mode() & 0o777` appears seven times and the `symlink_metadata(..).file_type().is_symlink()` check three times, all in the setup tests. The refusal text `harness data path {} resolves to {}, outside {}; remove the link, keep the data inside {}, or open it with write = ["{}"] if that is intended` is spelled out three times. The Codex and Agy launch tests are twins, as are the unsearchable-parent and read-only-parent tests.

Prior lesson in this area: specs 3j70 (picker), 3j71 (status) and 3j73 (emulator render) split oversized test files along what the tests pin and kept every behavior; helper substitution can make neighbors look alike and add a Code Duplication finding, so the architect compares the CodeScene scan before accepting (3j73 added four, a named constant cleared two). Named behaviors that differ only in their inputs stay separate tests when a table would hide their names.

Alternatives rejected: five sibling files in `tests/confine/` (they would edit `main.rs` for the `mod` lines and detach the helpers from the one file that uses them; child modules of `harnesses` need no change outside the scope); table-driving the six per-harness plans of `harness_data_writable_and_skipped_lists_are_exact_per_harness` (each has its own fixture and its own expectation: a table hides what each pins); five modules with one per harness (a Codex module would hold guard and plan-refusal tests that call no Codex code, and its F7 test is a sibling of a `plan.rs` test); an `expected_codex_argv()` function or a `SANDBOX_PREAMBLE` constant for the exact-argv test (single-caller, to cut lines); merging the credential environment list with the copies in `wrap_and_sockets.rs` and `grants_links_and_env.rs` (another file; a separate follow-up, section 3); moving `confine_info_grants_are_sorted_deduplicated_and_include_implicit_harness_config` to `harness_config.rs` (another file; it is parked in `plan.rs`).

## 2. Target shape

All tests keep their bodies (every literal, expected string and `expect` message that names an assertion) except where a section below says a helper or a loop replaces a repeated shape. Child modules start with `use super::*;` (they reach `main.rs` items through the parent's own `use super::*`, the mechanism `harnesses.rs` already uses). Line numbers are those of `tests/confine/harnesses.rs` at `4db7cc4`. When a test is cut out of an old one, it takes the `let` bindings its own assertions read, and only those: a binding declared in one range and read in another goes with the reader (clippy `-D warnings` rejects an unused one).

### 2.1 `tests/confine/harnesses.rs` (parent, shared helpers)

`use super::*;`, the four `mod` lines (`plan`, `setup`, `validation`, `wrap`) and three private helpers, each used by two or more modules:
- `fn plan_for(fixture: &Fixture, harness: Harness, request: ConfineRequest) -> anyhow::Result<confine::Plan>` is `confine::plan(&request, harness, &fixture.cwd, &fixture.host())`. It derives two of the four arguments from the fixture and replaces the 36 four-line calls that pass `fixture.cwd` (line 72 passes `fixture.home`, so that call stays `confine::plan`).
- `fn canon(path: &Path) -> PathBuf` is `std::fs::canonicalize(path).expect("canonical path")`. It replaces the `canonicalize(..).expect("<name>")` calls; the assertion that follows names the value.
- `fn text(path: &Path) -> String` is `path.to_string_lossy().into_owned()`.

### 2.2 `wrap.rs` (the argv Codex and Agy launch with), 5 tests

- `fn assert_launch_argv_matches_plan_wrap(harness: Harness, program: &str)` (private, two callers): builds the default plan for `harness` with `.with_bwrap(PathBuf::from("bwrap"))`, calls `confine::launch_argv(&plan, "confinement notice", vec![program.into(), "--remote".into()], harness)` and asserts it equals `plan.wrap(vec![program.into(), "--remote".into()])`.
- `codex_launch_argv_matches_plan_wrap` and `agy_launch_argv_matches_plan_wrap`: one line each (`Harness::Codex, "codex"` and `Harness::Agy, "agy"`).
- From `codex_plan_wraps_own_socket_dir_with_read_only_and_read_write_variants` (three tests, each builds its own plan; `const CREDENTIAL_ENV: [&str; 42]` holds the names of lines 204 to 245 and the loop over them stays in the exact-argv test):
  - `codex_wrap_without_a_socket_dir_emits_the_exact_argv`: setup lines 128 and 129 (the fixture and the `.codex` directory, which the argv binds at 291 to 293), the plan without a socket dir (143 to 156), the path variables and the expected argv (157 to 317), the `assert_eq!` at 318. It does not need line 130 (`auth.json`).
  - `codex_wrap_binds_the_socket_dir_read_only_for_the_tui_and_read_write_for_the_app_server`: 128, 129, the plan with the socket dir (131 to 142), `wrapped` and `server` (319 to 322), `socket` and `target` (329 to 338), the window asserts and the two `--chdir` neighbor asserts (339 to 350).
  - `only_the_app_server_binds_the_session_identity_after_the_codex_home_and_before_the_remounts`: 128, 129, 131 to 142, 319 to 328 (it needs `wrapped` for the negative assert at 356, `server` and `session`), 351 to 369.

### 2.3 `plan.rs` (what each harness's plan opens for writing or skips), 15 tests

- Kept with their bodies: `harness_config_default_opens_only_the_harness_root` and `confine_info_grants_are_sorted_deduplicated_and_include_implicit_harness_config` (the second is parked here, section 1).
- From `codex_is_accepted_and_write_guards_are_reciprocal`: `codex_plan_opens_its_own_root_for_writing` (lines 5 to 18). From the wrap test: `codex_plan_leaves_the_auth_file_visible` (setup 128 to 130, the default plan, and the `hidden_paths` assert at 372; the `writable` assert at 371 is dropped because `codex_plan_opens_its_own_root_for_writing` pins it).
- From `agy_plan_binds_only_antigravity_data_by_default`: `agy_plan_opens_only_the_antigravity_data_directory` (400 to 434; the default plan and the six assertions at 424 to 434) and `the_harness_config_grant_opens_the_whole_agy_root` (the `granted` plan and two asserts at 436 to 447; it repeats the fixture setup of lines 401 to 410 and the `canonicalize` lines 419 to 423 it needs).
- From `harness_data_writable_and_skipped_lists_are_exact_per_harness`, one test per harness, each with its own fixture and the comment that heads its block: `claude_data_plan_lists_exactly_its_directories_and_files_as_writable` (670 to 717), `omp_data_plan_lists_databases_with_their_sidecars_in_sorted_order` (719 to 785), `omp_without_a_stats_database_lists_no_stats_paths` (787 to 813), `agy_data_plan_adds_only_the_antigravity_directory` (815 to 830), `generic_data_plan_opens_only_the_workspace` (832 to 844, with the comment of line 832) and `codex_data_plan_opens_only_the_workspace_even_when_its_root_is_hidden` (846 to 861, with the one-line comment "Codex opens nothing as harness data, even with its root hidden").
- From `harness_data_mounts_skip_missing_or_non_dir_root_and_refuse_dangling_dir_link`: `a_missing_claude_root_opens_only_the_workspace` (867 to 878), `a_claude_root_that_is_a_file_opens_only_the_workspace` (880 to 895), `a_missing_data_file_is_skipped_not_writable` (919 to 941).

### 2.4 `validation.rs` (which paths the plan and the guards refuse, and in which order), 15 tests

- `fn outside_root_error(link: &Path, target: &Path, root: &Path) -> String` (private, three callers): the refusal text of section 1, with `target` as both the resolved path and the `write = [..]` suggestion and `root` as both the root and the keep-inside path.
- From `codex_is_accepted_and_write_guards_are_reciprocal` (every assert moves unchanged, in this order; each test creates its own fixture and the `.codex` directory only where the test reads it): `write_guard_refuses_the_state_directory_and_allows_the_runtime_directory` (the five `check_write_allowed` asserts, 19 to 48, including the created `state/nested` child), `unhide_guard_refuses_home_state_runtime_and_the_admin_token` (the `check_unhide_allowed` asserts at 50 to 67 and the admin-token loop at 114 to 124) and `a_generic_plan_refuses_home_as_cwd_and_writes_over_the_root_state_or_runtime` (lines 68 to 113; the three `write` cases become a loop over `[String::from("/"), text(&fixture.state), text(&fixture.runtime)]`, each asserted `is_err`).
- From `symlinked_harness_data_paths_are_refused_before_setup`: `a_claude_data_link_outside_the_root_is_refused_before_setup` (497 to 524, using `outside_root_error`) and `an_omp_data_link_into_the_state_directory_is_refused_before_setup` (526 to 547).
- From `harness_data_mounts_skip_missing_or_non_dir_root_and_refuse_dangling_dir_link`: `a_dangling_data_directory_link_is_refused` (897 to 917).
- From `harness_data_validation_checks_claude_home_file_and_check_order`: `a_claude_json_link_to_a_directory_is_refused_with_home_as_the_root` (947 to 972), `a_claude_json_link_to_a_nested_file_is_refused_with_home_as_the_root` (974 to 1002), `an_explicit_write_still_fails_against_the_runtime_directory` (1004 to 1029), `the_inside_root_check_fires_before_the_state_directory_guard` (1031 to 1047), `data_sources_are_checked_before_data_directories` (1049 to 1069), `data_directories_are_checked_before_data_files` (1071 to 1092).
- From `codex_ignores_symlinked_root_and_claude_allows_home_file_link_and_explicit_write_hits_state_guard`: `a_codex_root_link_into_the_state_directory_is_not_refused_or_opened` (F7, 1156 to 1174), `a_claude_json_link_to_a_file_in_home_is_accepted_and_writable` (F8a, 1176 to 1194) and `an_explicit_write_under_the_state_directory_still_fails_the_guard` (F8b, 1196 to 1227, keeping its comment).

### 2.5 `setup.rs` (what `ensure_data_dirs` and `ensure_data_files` create or refuse before launch), 14 tests

- `fn mode_of(path: &Path) -> u32` (the permission bits, `& 0o777`, of `std::fs::metadata(path)`) and `fn is_symlink(path: &Path) -> bool` (the `symlink_metadata` file type is a symlink): private to this module, where all seven mode checks (459, 569, 1106, 1141, 1250, 1291, 1321) and the three symlink checks (1247, 1273, 1318) live.
- `fn assert_symlink_with_mode(link: &Path, target: &Path, mode: u32)`: asserts `is_symlink(link)` and `mode_of(target) == mode`. Callers: `existing_data_dir_symlinked_elsewhere_keeps_its_target_mode` and `sidecar_symlinked_to_a_file_keeps_that_files_mode`.
- `fn assert_no_data_dir_under_parent_mode(mode: u32)`: creates the Agy `.gemini` parent in a fresh fixture, sets `mode`, calls `ensure_data_dirs(Harness::Agy, ..)`, restores `0o755` before any assertion, then asserts the call failed and `antigravity-cli` does not exist. Callers: `unsearchable_parent_fails_the_launch_with_the_metadata_error` (`0o000`) and `read_only_parent_fails_the_launch_with_the_create_error` (`0o500`).
- Kept with their bodies except where these helpers apply (nine): `ensure_data_dirs_creates_agy_data_only_when_root_exists`, `existing_data_dir_symlinked_elsewhere_keeps_its_target_mode`, `dangling_data_dir_symlink_is_left_for_the_plan`, `missing_data_dir_is_created_private_with_default_parents`, `sidecar_symlinked_to_a_file_keeps_that_files_mode`, `dangling_sidecar_symlink_still_fails_the_launch`, `data_dir_symlink_loop_still_fails`, `unsearchable_parent_fails_the_launch_with_the_metadata_error`, `read_only_parent_fails_the_launch_with_the_create_error`.
- From `omp_sidecars_cover_existing_agent_and_stats_databases_only`: that test keeps its name and lines 552 to 578; `claude_and_generic_get_no_omp_sidecars` takes 580 to 592 (its own tempdir).
- From `ensure_data_dirs_and_files_pin_errors_and_permissions`: `an_existing_data_dir_keeps_its_mode` (1097 to 1112), `a_data_path_that_is_a_file_is_refused` (1114 to 1127) and `an_existing_sidecar_keeps_its_mode_and_a_db_directory_gets_none` (1129 to 1150).

### 2.6 Test names and count

The old 23 tests become 49: 14 names stay, 9 are removed and 35 are added (5 + 15 + 15 + 14 tests in the four modules, less the 14 kept names). Removed (the split tests): `codex_is_accepted_and_write_guards_are_reciprocal`, `codex_plan_wraps_own_socket_dir_with_read_only_and_read_write_variants`, `agy_plan_binds_only_antigravity_data_by_default`, `symlinked_harness_data_paths_are_refused_before_setup`, `harness_data_writable_and_skipped_lists_are_exact_per_harness`, `harness_data_mounts_skip_missing_or_non_dir_root_and_refuse_dangling_dir_link`, `harness_data_validation_checks_claude_home_file_and_check_order`, `ensure_data_dirs_and_files_pin_errors_and_permissions`, `codex_ignores_symlinked_root_and_claude_allows_home_file_link_and_explicit_write_hits_state_guard`. Kept: `codex_launch_argv_matches_plan_wrap`, `agy_launch_argv_matches_plan_wrap`, the two parked in `plan.rs`, `omp_sidecars_cover_existing_agent_and_stats_databases_only` and the nine kept bodies of `setup.rs` (one of the nine, `ensure_data_dirs_creates_agy_data_only_when_root_exists`, is old test 5; the 14 kept names are 2 + 2 + 1 + 9).

## 3. Out of scope

- The 42-name credential environment list is also spelled in `tests/confine/wrap_and_sockets.rs`, `grants_links_and_env.rs`, `tests/grant.rs` and `src/confine.rs`; one shared constant is a separate spec.
- `tests/confine/real_bwrap.rs` (18 findings) and the other confine files.
- Any change to an assertion's meaning, a literal, a message or a fixture file. Renaming a test other than those listed. Any `src/` change.
- The Large Assertion Blocks of `codex_wrap_without_a_socket_dir_emits_the_exact_argv` and `claude_data_plan_lists_exactly_its_directories_and_files_as_writable` (literal expectations; `docs/cs-false-positive-candidates.md` row 4 classifies the shape). The exact-argv test is expected to stay a Large Method (about 95 lines after the helpers; the 38-line and 18-line argv blocks are the test); the architect records it as accepted in the review record, and no single-use helper or constant is added to clear it.

## 4. Acceptance

Run from the checkout on `develop` after the change (`CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2`; the suite passes in a hosted session with its ambient environment, per AGENTS.md):
1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `git diff --check` pass with no output (the judge: their exit codes).
2. `cargo test --test confine` passes, and the `--list` comparison is exact: both lists normalized to the last path segment (strip everything up to the final `::`), sorted, `comm` shows only the nine removed and the 35 added names, the 14 kept names equal on both sides, 49 harness tests in all (`cargo test --test confine -- --list` shows 209 - 23 + 49 = 235 tests). The developer saves the base list before editing.
3. `cargo test` (all suites) passes; the developer states the counting method (the sum of the `passed` fields of the `test result` lines).
4. `git status --short` lists only `tests/confine/harnesses.rs` (modified) and the four new files (the architect, at review).
5. `wc -l tests/confine/harnesses.rs tests/confine/harnesses/*.rs` shows each file under 1,000 lines (the architect).
6. The architect's `scripts/codescene-count.sh scan --index` and `compare` against `target/scratch/base-3j73` report no new rule and function pair other than a finding that moved with its test (the compare lists a moved finding as added; the architect reads each by rule and function). A finding left in place is recorded with its reason, not contorted away.
7. Every test is a contract test over unchanged `src/`: it passes on the base, so there is no red phase.

## 5. Mutation check

The developer names, for each behavior below, the repo test that fails on a mutant; the tester reruns them. Mutants edit production code in a scratch snapshot only (isolated: none re-executes the binary). The tester picks the exact site and names, per mutant, the test that must fail:
- `check_write_allowed` (`src/confine.rs:258`): allow a state-directory child when `explicit` is true. Expected: `write_guard_refuses_the_state_directory_and_allows_the_runtime_directory`.
- `check_unhide_allowed` (302): skip the runtime-directory overlap. Expected: `unhide_guard_refuses_home_state_runtime_and_the_admin_token`.
- `secure_data_dir` (`src/confine/harness_data.rs:325`, called by `ensure_data_dirs`): create with `0o755` for `0o700` (the tester records its umask: under `022` the mutant is visible, under `077` it is not). Expected: `ensure_data_dirs_creates_agy_data_only_when_root_exists`, `missing_data_dir_is_created_private_with_default_parents`.
- `ensure_sidecars` (366): `0o600` to `0o644`. Expected: `omp_sidecars_cover_existing_agent_and_stats_databases_only`.
- `validate_harness_data_paths` (427): check files before directories; check directories before sources. Expected: `data_directories_are_checked_before_data_files`, `data_sources_are_checked_before_data_directories`.
- The Codex wrap: drop the app-server identity bind, put it after the first remount, or add it to the TUI wrap. Expected: `only_the_app_server_binds_the_session_identity_after_the_codex_home_and_before_the_remounts` (the tester finds the site in the plan builder; the consultant walked these three from the test side only).
- Plan data lists: add a directory to the Claude data list; list `stats.db` when it is a directory. Expected: `claude_data_plan_lists_exactly_its_directories_and_files_as_writable`, `omp_without_a_stats_database_lists_no_stats_paths`.
- Liveness rule: each of the 35 added tests must fail on a mutant of its own named behavior, not only on a mutant that breaks every literal; the developer names the pair, the tester confirms; a new test no mutant can fail is reported.
A survivor in committed code becomes a row of `docs/verification-debt.md` or a hardening spec, per AGENTS.md.

## 6. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `harnesses.rs` has 1,392 lines and 23 tests | `wc -l`, `cargo test --test confine -- --list` | probed at `4db7cc4` |
| Nothing outside the file names `harnesses::` | `rg harnesses:: tests docs scripts .github` | probed (only older specs) |
| The credential environment list also appears in four other files | `rg CARGO_REGISTRIES_CRATES_IO_TOKEN src tests` | probed |
| `check_write_allowed` and `check_unhide_allowed` are at `src/confine.rs:258` and `:302` | `src/confine.rs` | read |
| `ensure_data_dirs` creates with `0o700` (325) and sidecars with `0o600` (366); `validate_harness_data_paths` is at 427 | `src/confine/harness_data.rs` | probed (`rg`) |
| `use super::*` in a grandchild module reaches the grandparent's imports | a throwaway three-level `rustc --edition 2024` file in `target/scratch`, deleted | probed (compiles and runs) |
| `confine::plan` returns `anyhow::Result<Plan>` | `src/confine/builder.rs:52` | read |

## 7. Order of operations

A test-only refactor: no validation, authorization or external side effect beyond the temp directories each test already creates; a failing edit leaves the tree unstaged for the architect. The developer works in the checkout, leaves everything unstaged and uncommitted, and saves the base `--list` before editing as `target/scratch/3j74-base.list`.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant Claude (a2amx-consultant, harness `claude`; its report does not state the model id); developer harness `agy`, planning, working and advisor models Gemini 4 Hydrogen (Medium) as it reported; tester harness `omp`, model `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0 on the spec. One BLOCKED from the tester on its process bound (below), adjudicated by the architect without a spec amendment.

Result: CodeScene `scripts/codescene-count.sh scan --index` of the staged tree against `target/scratch/base-3j73` (base `4db7cc4`): 648 to 634 (tests 596 to 582; src 32 and other 20 unchanged). `tests/confine/harnesses.rs` cleared Code Duplication 6, Large Assertion Blocks 3, Large Method 5 and Low Cohesion 1. Added: one Large Method, `wrap.rs::codex_wrap_without_a_socket_dir_emits_the_exact_argv` (line 77, 115 lines against the threshold 70), which section 3 expected to stay: the expected bwrap argv is the test; accepted, candidate row 20 in `docs/cs-false-positive-candidates.md`. The file went from 1,392 lines to 22 plus four modules of 246 to 383 lines. Fresh checks by the architect on the staged tree: `cargo fmt --check`, `git diff --cached --check`, `cargo clippy --all-targets -- -D warnings`, full `cargo test` (2125 passed, 0 failed, 3 ignored, the sum of the passed fields of the `test result` lines; the developer's count is the same), `cargo test --test confine` 235 tests and the normalized `--list` comparison exact (9 removed, 35 added, 14 kept). Architect mutants on the checkout, restored by checksum: the root-membership test of `check_inside` (`src/confine/harness_data.rs`) forced false (killed by `a_claude_data_link_outside_the_root_is_refused_before_setup`, `the_inside_root_check_fires_before_the_state_directory_guard` and `data_directories_are_checked_before_data_files`), the parent creation in `secure_data_dir` removed (killed by `missing_data_dir_is_created_private_with_default_parents`), `ensure_data_files` sidecars for any entry instead of regular files (killed by `an_existing_sidecar_keeps_its_mode_and_a_db_directory_gets_none`). Tester: static comparison of every old body against the split found no dropped, weakened, duplicated or reordered assertion (the one allowed drop is the `writable` assert of old line 371); 17 spec and extra mutants and one behavior mutant per added test, all killed; five reruns of the 49 tests each passed.

Survivors, named: (1) making `launch_argv` use `wrap_app_server` on the default plan: equivalent, the default plan has no socket dir, so both emit the same argv; a mutant that really replaces the argv is killed by `codex_launch_argv_matches_plan_wrap`. (2) `secure_data_dir` as a no-op on a dangling symlink: equivalent for that scenario (it leaves the link untouched); the version that removes the link is killed by `dangling_data_dir_symlink_is_left_for_the_plan`. No unclassified survivor, no gap on a security or delivery path.

Process deviation (tester, architect adjudicated): the tester's confined session has `ulimit -u` soft and hard 306 (the count was 6), so `ulimit -u <count + 300>` was refused once the count had grown past 6 (raising a hard limit is not allowed). The runs executed under the inherited bound, which never exceeds count + 300; the process-count guard (`pgrep -c -x a2amx` start + 40) held (final count 1). The architect ruled the bound satisfied in effect and recorded it here as inherited, not installed; the owner is told.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Claude) | split by line ranges gave `session` (323 to 328) to the socket-dir test but only the identity test reads it (clippy unused binding, the identity test would not compile); the identity test also needs `wrapped` for its negative assert at 356 and its name did not cover that | per-test setup lines stated; the test renamed `only_the_app_server_binds_the_session_identity_...` (architect miss: bindings assigned by range, not by first use) |
| Draft review | consultant | the module axis mixed harness (codex, agy) and concern (plan, validation, setup); three "codex" tests called no Codex code and the Codex and Agy plan tests had siblings in `plan.rs` (architect miss) | four modules by concern: wrap, plan, validation, setup |
| Draft review | consultant | the constants would not take the exact-argv test under 70 lines (about 95 to 115); `SANDBOX_PREAMBLE` was a single-caller constant to cut lines | `SANDBOX_PREAMBLE` dropped, `CREDENTIAL_ENV` kept, the residual Large Method recorded in section 3 and as candidate row 20 |
| Draft review | consultant | the claim that every shared helper has two modules was false for `mode_of` and `is_symlink` (all callers in the setup tests); `is_symlink` counted five, three exist (architect miss: claim from recall) | both helpers moved into `setup.rs`; counts fixed |
| Draft review | consultant | `[ "/", text(..), text(..) ]` mixes `&str` and `String`; wrong counts (five `check_write_allowed` asserts, six Agy asserts, 36 `plan_for` sites); mutant site is `secure_data_dir`, and its 0o755 mutant is visible only under umask 022; a duplicate `writable` assert at 371; the comment of line 832 heads two blocks | all fixed in the spec before the lock |
| Tester pass | tester and architect | `ulimit -u count + 300` could not be installed (above) | architect ruling and the deviation recorded |
| Tester pass | tester | six first mutant probes (L03, L04, L06, L08, L14, L17) were invalid (the mutation did not apply or did not compile) | replaced by C07 to C12, not credited |
| Architect review | architect | CodeScene added one Large Method on the exact-argv test (a finding the spec predicted) | accepted, not contorted (above) |

Change tags: the four-module split by concern, the nine splits into named tests, `plan_for`, `canon`, `text` (a fixture shorthand that derives two of four arguments and a path-to-string, used 36 and many times), `mode_of`, `is_symlink`, `assert_symlink_with_mode`, `assert_no_data_dir_under_parent_mode` (twin tests became two one-line calls), `outside_root_error` (one refusal text spelled three times), `assert_launch_argv_matches_plan_wrap` (twin tests) and `CREDENTIAL_ENV` (names a 42-entry contract list): `engineering`, each chosen by the consultant's attack on the shape or by what the old text repeated, not by the finding count. No `cs-driven` change that is harder to read. The finding left in place (`wrap.rs` Large Method) is a literal expectation, accepted with its reason.
