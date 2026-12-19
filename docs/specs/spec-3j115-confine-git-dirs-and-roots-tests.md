# Spec 3j115: confine git-dir and harness-data tests split into one named test per scenario

## 0. Status

LOCKED. Context `a2amx-confine-git-dirs-3j115-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `3c6a7dc` (spec 3j114 committed, not pushed).

Scope (may edit): `tests/confine/git_dirs_and_roots.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, every other `tests/confine/` module (including `main.rs`), `tests/common/`.

Public test seams: `confine::plan`, `confine::git_common_dir`, unchanged. Behavior-preserving test refactor: every scenario keeps its inputs and asserted values; only the grouping, the local helpers and the test names of the three split tests change. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j114c/findings.tsv` (399 findings) has three Large Method rows in `tests/confine/git_dirs_and_roots.rs` (line 52, 79 lines; line 137, 152 lines; line 444, 76 lines; threshold 70) from one cause: a test runs several independent scenarios, each with its own `Fixture::new()` or its own directories, one after another.

- `implicit_git_writes_inside_default_hides_are_refused` (line 52): a refused direct `.git` pointer, a refused `commondir` pointer, an explicit write that allows it, `no_default_hides` that allows it. The first two build a request that must fail and write the same `match confine::plan(..) { Ok(_) => panic!(..), Err(error) => error }` block; the four share one `Fixture` and the hidden git directory (`~/.ssh` with `HEAD` and `objects`); scenarios 1, 3 and 4 also use the `direct` repository, scenario 2 uses `metadata` and `commondir-repo` instead.
- `harness_data_links_stay_inside_expected_locations` (line 137): eight scenarios, each on its own `Fixture::new()`; five link `~/.claude/todos` to a different target; three are refused and five accepted.
- `git_common_dir_pointer_requires_git_shape` (line 444): one `Fixture`; five assertions on how the shape of a `.git` metadata directory (`HEAD`, `objects`) decides `git_common_dir` (each depends on the state the one before left), then two pointer targets (`~/.config`, `~/.ssh`) that depend only on `home`, and a plan on the second.

The `Ok(_) => panic!` block occurs 8 times in this file (`rg -c 'Ok\(_\) => panic!' tests/confine/git_dirs_and_roots.rs`); the three tests are about 300 of the file's 744 lines.

Alternatives rejected: a table of scenarios for `harness_data_links_*` (the scenarios assert different things: an error text, a writable set, a hidden set; a row type would hide what each case varies); a helper in `main.rs` shared with `plan_basics.rs` and `plan_limits.rs` (`plan_error` there takes the request and always plans `Harness::Generic` in `fixture.cwd`, and these sites vary the harness and the cwd; five arguments would be a new Excess Number of Function Arguments row; the helper below is local to this file); moving the file's other tests (they are not Large Methods).

## 2. Target shape

All new helpers are private to `git_dirs_and_roots.rs`.

1. `fn plan_refusal(fixture: &Fixture, harness: Harness, cwd: &Path, request: ConfineRequest) -> String`: runs `confine::plan(&request, harness, cwd, &fixture.host())`, panics with `unexpected plan success for {request:?}` on `Ok`, returns `error.to_string()`. Used by every refused-plan site of the three split tests. The 3 other `Ok(_) => panic!` blocks of this file (lines 325, 342, 380) stay as they are; the other 5 (71, 97, 148, 169, 187) are inside the split tests. The panic text `unexpected plan success for {request:?}` replaces five specific panic messages; panic texts are not assertions.
2. `implicit_git_writes_inside_default_hides_are_refused` is replaced by:
   - `git_directory_pointer_into_a_default_hide_is_refused` (the `direct` repository),
   - `commondir_pointer_into_a_default_hide_is_refused` (the `metadata` and `commondir-repo` directories),
   - `explicit_write_of_a_default_hidden_git_directory_makes_it_writable` (`write = [hidden_git]`, plan in `direct`),
   - `disabling_default_hides_makes_a_hidden_git_directory_writable` (`no_default_hides = true`, plan in `direct`).
   They share `fn hidden_git_directory(fixture: &Fixture) -> PathBuf` (writes `HEAD` and creates `objects` under `~/.ssh`, returns `~/.ssh`) and `fn git_pointer_repo(fixture: &Fixture, name: &str, git_dir: &Path) -> PathBuf` (creates `cwd/<name>` with a `.git` file `gitdir: <git_dir>`); the two refusals assert both `git directory` and `resolves to the hidden path` on `plan_refusal`'s text.
3. `harness_data_links_stay_inside_expected_locations` is replaced by eight tests, each building its own `Fixture`:
   - refused (`harness data path` and `outside` in the error): `harness_data_symlink_into_a_hidden_directory_is_refused`, `harness_data_file_symlink_to_a_hidden_file_is_refused`, `harness_data_symlink_outside_its_root_is_refused`;
   - accepted: `explicit_write_of_the_target_allows_a_harness_data_link_outside_its_root` (`~/.config` target), `a_symlinked_claude_root_makes_its_target_writable` (dotfiles root), `explicit_write_of_a_hidden_target_allows_a_harness_data_link_into_it` (`~/.ssh`), `a_harness_data_link_inside_its_root_stays_hidden_and_not_writable` (the `ide` link), `a_claude_home_data_file_is_accepted` (`.claude.json`).
   Shared helper: `fn link_claude_todos_to(fixture: &Fixture, target: &Path)` (`create_dir_all` of `~/.claude`, then a `todos` symlink to `target`; it does not create `target`: the fixture makes `~/.ssh`, the two `~/.config` tests create `~/.config` before linking, the in-root test creates `ide` first), used by five tests: hidden `~/.ssh`, outside `~/.config` (refused), explicit `~/.config`, explicit `~/.ssh`, in-root `ide`. The file-symlink (`history.jsonl`), symlinked-root and `.claude.json` tests build their different layouts themselves.
4. `git_common_dir_pointer_requires_git_shape` is replaced by `git_common_dir_needs_head_and_an_objects_directory` (the metadata, `HEAD` and `objects` assertions, in the same order and with the same on-disk state between assertions: none, then `objects` directory, then `HEAD` only, then `objects` as a file, then `objects` directory again and `.is_some()`) and `git_pointers_into_home_config_and_ssh_are_not_common_dirs_and_the_ssh_one_stays_hidden` (the `config-worktree` and `plain` cases, both built with `git_pointer_repo`, and the plan on `plain` asserting `~/.ssh` hidden and not writable). The `worktree` of the first test stays hand-written: its `.git` file is the relative `gitdir: ../metadata`, an input that must not change. Local helper `fn common_dir(worktree: &Path, home: &Path) -> Option<(PathBuf, PathBuf)>` canonicalizes the worktree and calls `confine::git_common_dir` (`src/confine/git.rs:117`).
5. No assertion is removed, weakened or merged; expected strings and the state each assertion needs stay (in particular the metadata directory's state between assertions in item 4: the order of the five assertions is the test). No `#[allow]`, `NOSONAR` or `nosemgrep` is added. Tests and helpers stay in the old tests' positions, the helpers next to `git_common_dir_with_timeout` and `setup_shape_valid_worktree`. Counts: 16 tests become 16 - 3 + 4 + 8 + 2 = 27.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | the three Large Methods and their line numbers (52/79, 137/152, 444/76) | `findings.tsv` rows for this file | probed |
| 2 | 16 tests in the file; `Ok(_) => panic!` 8 times | `rg -c` | probed |
| 3 | state per scenario: all four `implicit_git_writes_*` scenarios share one `Fixture`; 1 needs `hidden_git` and `direct`, 2 needs `hidden_git`, `metadata`, `commondir-repo`, 3 and 4 need `hidden_git` and `direct`; no scenario reads a file another scenario's assertion wrote. All eight `harness_data_links_*` scenarios have their own `Fixture`. All seven `git_common_dir_*` assertions share one `Fixture`; the five metadata ones depend on each other in order, `config-worktree` and `plain` only on `home` | read |
| 4 | the file's imports (`symlink`, `PathBuf`, `Path`) come through `use super::*` | `tests/confine/main.rs` | read |
| 5 | `confine::git_common_dir(cwd: &Path, home: &Path) -> Option<(PathBuf, PathBuf)>` is public | `src/confine/git.rs:117` | probed |

## 4. Out of scope

`grant_writes_and_create.rs:52`, `grants_runtime.rs`, `notices_and_preflight.rs`, `plan_basics.rs`; the file's Low Cohesion row; moving the 3 remaining `Ok(_) => panic!` blocks; a bug found in the plan code (backlog).

## 5. Acceptance

- `cargo test --test confine` passes twice, 263 tests become 274 (16 tests become 27 in this file; the developer states the base from `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn implicit_git_writes_inside_default_hides_are_refused|fn harness_data_links_stay_inside_expected_locations|fn git_common_dir_pointer_requires_git_shape" tests` finds nothing.
- Every `assert!` / `assert_eq!` expected value of the old three tests is present in the new tests (architect compares from `git diff -U0`).
- Whole-tree scan compared with `target/scratch/cand-3j114c`: the three Large Method rows cleared, nothing added (architect runs it). A Code Duplication row on the explicit-write pair or the three refusals is handled by the architect: one more helper only if a senior developer would write it anyway, otherwise recorded as a false-positive candidate with the reason `distinct scenarios, each named`.
- Tester mutation pass (scratch snapshot): drop the hidden-path check for a `commondir` pointer; let a `todos` link outside the harness root through; drop the explicit-write allowance; let `no_default_hides` keep the refusal; make the harness-data refusal fire for the in-root link; make `git_common_dir` accept a missing `HEAD`; accept `objects` as a file; plus any the spec does not name.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity (Gemini Helium Medium); tester OMP openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0 (one FIX round, below, widened section 2's helper list without changing a rule).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | "5 other `Ok(_) => panic!` blocks stay": 5 of the 8 are inside the split tests, 3 stay | spec: 3, with line numbers |
| draft review | consultant | shared-state claims wrong (which scenarios share a Fixture; which need `direct`) | claims row 3 rewritten from the file |
| draft review | consultant | `link_claude_todos_to` sites not named (five links, spec said four) | five sites named, helper does not create the target |
| draft review | consultant | test names that did not say what they prove; duplication handling and test-count basis unstated | names changed, duplication note and `-- --list` basis added |
| architect review | architect | first implementation scanned 400: four Code Duplication rows on the four successful-plan tests | FIX round: `plan_in` and `assert_writable` helpers at all matching sites; scan 396 (`engineering`: one success twin of `plan_refusal`) |
| tester pass | tester | first two mutants did not touch the hidden-path guard; not credited and rerun as builder guard bypasses; a filter-only bypass survived because `release_operator_writes` removed the entry, rerun as the shared-predicate mutant | none needed |

Times: consultant about 6 min, developer about 20 min over 2 rounds, tester about 25 min. Scan 399 to 396: three Large Method rows cleared in `git_dirs_and_roots.rs`, none added. Confine tests 263 to 274. Tester: 13 isolated mutants, all killed, no survivors. Architect fresh checks: `cargo test --test confine` 274 passed, clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean, zero suppressions added. Beyond the spec's list the developer also used `plan_in` and `assert_writable` at six matching sites in other tests of the same file, as the FIX message asked; no behavior changed. Change tags: all `engineering` (each test is one named scenario; the helpers remove repeated setup).
