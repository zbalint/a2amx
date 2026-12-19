# Spec 3j116: confine prompt-option, notice and launch-argv tests as named tests with one-shot assertions

## 0. Status

LOCKED. Context `a2amx-confine-notices-3j116-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `ef24884` (spec 3j115 committed, not pushed).

Scope (may edit): `tests/confine/notices_and_preflight.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, every other `tests/confine/` module (including `main.rs`), `tests/common/`.

Public test seams, unchanged: `confine::notice`, `confine::plan`, `confine::launch_argv`, `a2amx::harness::append_system_prompt`, `a2amx::harness::validate_prompt_options`. Behavior-preserving test refactor: every scenario keeps its inputs and asserted values; only grouping, helpers and test names of the touched tests change. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j115b/findings.tsv` (396 findings) has, for this file: Large Method at line 165 (151 lines, threshold 70) and five Large Assertion Blocks (lines 4, 38, 126, 165, 325; a run of four or more consecutive assertions in one test).

- `prompt_file_options_are_refused_for_confined_harnesses` (165) is ten independent scenario groups: three `append_system_prompt` refusals (claude file option, omp existing file value, omp relative file value), two `--` separator acceptances, four exact error texts from `validate_prompt_options` (lines 235, 245, 259, 273), an empty-value acceptance, a Codex/Agy pass-through and a Generic pass-through. They share no state except the temp `root` directory some of them use. State that makes a case meaningful: OMP's existing-file check is `is_file()` (`src/harness.rs:935-943`), so every OMP, Codex or Agy case that passes `root.path()` needs `prompt.txt` WRITTEN in `root` (the separator case, the existing-file message case, the relative refusal, the Codex/Agy loop); without the file the case passes even if the code under test is deleted. The empty-value case needs only `root` (`root.join("")` is a directory), kept to preserve its inputs.
- Lines 4, 38, 126 and 325 are runs of consecutive assertions about one result: four `contains`/`ends_with` checks on a notice, five on a capped notice, four `assert_eq!(result[i], ..)` on one argv, three on the launch argv.

Alternatives rejected: a table of (argv, harness, expected) rows for the five exact messages (each row's expected value is a different message; named tests say what each pins, and AGENTS.md forbids growing a test by a row); a shared `main.rs` helper (every site is in this file); splitting the `notice_*` tests into new modules (they are small).

## 2. Target shape

All helpers are private to `notices_and_preflight.rs`.

1. `prompt_file_options_are_refused_for_confined_harnesses` is replaced by named tests, each its own scenario and, where it needs one, its own `tempfile`:
   - `append_system_prompt_refuses_the_claude_file_option` (`Path::new(".")`)
   - `append_system_prompt_refuses_an_omp_value_naming_an_existing_file` (the `NamedTempFile`, `Path::new(".")`)
   - `append_system_prompt_refuses_an_omp_value_naming_a_relative_existing_file` (`prompt.txt` written in a temp dir)
   - `prompt_options_after_the_argument_separator_are_not_checked` (the claude case with `Path::new(".")` and the omp case with `prompt.txt` written in a temp dir)
   - `a_missing_append_system_prompt_value_is_refused_with_its_message`
   - `the_append_system_prompt_file_option_is_refused_with_its_message_also_in_the_value_position` (the two `confinement cannot be combined with --append-system-prompt-file` cases)
   - `omp_existing_file_value_is_refused_before_a_trailing_missing_value` (`prompt.txt` written in a temp dir)
   - `omp_empty_append_system_prompt_value_is_accepted` (`root`)
   - `codex_and_agy_accept_append_system_prompt_file_values` (the loop; `prompt.txt` written in a temp dir)
   - `append_system_prompt_returns_generic_argv_unchanged`
   Local helpers, placed just above the first new test, each used by 4 sites and owning the `&str` to `String` conversion: `fn prompt_error(argv: &[&str], harness: Harness, cwd: &Path) -> String` (`validate_prompt_options`, `unwrap_err().to_string()`; the four message tests); `fn append_notice(argv: &[&str], harness: Harness, cwd: &Path) -> anyhow::Result<Vec<String>>` (`append_system_prompt` with the fixed `"notice"`; the three refusals and the generic test); `fn prompt_accepted(argv: &[&str], harness: Harness, cwd: &Path) -> bool` (`validate_prompt_options(..).is_ok()`; the claude separator, omp separator, empty-value and Codex/Agy loop sites). A temp directory with `prompt.txt` written is built by the four tests that need it (relative refusal, separator, existing-file message, Codex/Agy loop) with the same two lines; if the scan flags a Code Duplication row there, the architect decides (a `fn prompt_dir() -> TempDir` is added only if a senior developer would write it anyway).
2. Large Assertion Blocks:
   - line 4: assert the three `contains` fragments (`Skipped missing paths:`, `Container engines are restricted.`, `/tmp is private`) in one `for fragment in [...] { assert!(notice.contains(fragment), "{fragment}") }` loop (better failure output), then the separate `ends_with` assertion; the run of asserts ends at two.
   - line 38: left as it is. Replacing the two count assertions by one array comparison leaves four consecutive asserts anyway and would be a metric rewrite; the row stays and is recorded as accepted (`docs/cs-false-positive-candidates.md`) unless the scan shows otherwise.
   - line 126: `prompt_notice_preserves_bubblewrap_separator` asserts `result[4..]` against `["--", "claude", "--append-system-prompt=old\n\nnotice", "--", "after"]` in one `assert_eq!`. This is stronger than the old test (it also pins `result[5]`, `"claude"`, and the length 9); the stricter pin is intended.
   - line 325 (`launch_argv_prefixes_generic_with_env_wrappers`): assert `generic[..3]` against `["/usr/bin/env", "--ignore-signal=INT", "/usr/bin/bwrap"]` in one `assert_eq!`; the `windows(4)` check stays.
   Every expected string stays; the line-126 slice adds the pins stated there; the other replacements assert the same values.
3. Tests and helpers keep their positions; the new tests replace the old test in place. The count in this file goes 12 to 21 (12 - 1 + 10).
4. No assertion is removed or weakened; no `#[allow]`, `NOSONAR` or `nosemgrep` is added; panic and assertion messages may be added.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at 165 (151 lines) and Large Assertion Blocks at 4, 38, 126, 165, 325 | `findings.tsv` | probed |
| 2 | the scenarios of the old test share only `root`; the NamedTempFile is used once | `notices_and_preflight.rs:165-316` | read |
| 3 | `validate_prompt_options(&[String], Harness, &Path) -> anyhow::Result<()>`; `append_system_prompt(Vec<String>, &str, Harness, &Path) -> anyhow::Result<Vec<String>>` | `src/harness.rs:977`, `:1009` | read |
| 3b | 12 tests in the file | `rg -c '^#\[test\]'` | probed |
| 4 | no other test or doc names the replaced test | `rg prompt_file_options_are_refused tests docs`: only the old test and this spec | probed |

## 4. Out of scope

`tests/confine/grants_runtime.rs`, `grant_writes_and_create.rs`, `plan_basics.rs` rows; Low Cohesion rows; anything in `src/`.

## 5. Acceptance

- `cargo test --test confine` passes twice (274 to 283 tests: the developer states the base from `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn prompt_file_options_are_refused_for_confined_harnesses" tests` finds nothing.
- Every expected value of the old tests is present in the new tests (architect compares from `git diff -U0`).
- Whole-tree scan against `target/scratch/cand-3j115b`: the Large Method row and the Large Assertion Block rows at lines 4, 126, 165 and 325 cleared (the one at 38 stays, section 2); nothing added (architect runs it). A row that stays is recorded with its reason, not contorted.
- Tester mutation pass in a scratch snapshot: each prompt-option refusal or acceptance mutated in `src/harness*.rs` and the notice builder (cap of 20, `and N more`, closing sentence, cwd always named, multibyte truncation), plus mutants the spec does not name.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity (Gemini Helium Medium); tester OMP openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0. Fix rounds after the first implementation: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | omp separator and Codex/Agy acceptance cases would be vacuous without `prompt.txt` written in the temp dir (`is_file()`); spec named only "a temp dir" | spec states the file state per case; the tester then proved it by deleting the write in scratch (the mutants survive without it) |
| draft review | consultant | spec said "five exact error texts" (four) and "the same values are asserted" (the line-126 slice adds `claude` and the length) | spec corrected; stronger pin declared intended |
| draft review | consultant | line 38 rewrite would leave four consecutive asserts and was cs-driven | dropped from the spec; line 38 left unchanged |
| draft review | consultant | the three refusals were an expected duplication cluster, names lost the precedence they pin | helpers `append_notice`, `prompt_error`, `prompt_accepted` added up front, names changed |
| architect review | architect | spec predicted the line-38 row would stay; the scan cleared it too (all five Large Assertion Block rows, 396 to 390) | no action; the row's cause was the surrounding test, not the assertions |

Times: consultant about 6 min, developer about 12 min over 1 round, tester about 25 min. Scan 396 to 390: Large Method -1 and Large Assertion Blocks -5 in `notices_and_preflight.rs`, nothing added. Confine tests 274 to 283. Tester: 20 isolated mutants (11 prompt/append, 5 notice, 2 launch, plus the vacuity probes), all killed, no survivors; its first wrapper mutant did not compile and was not credited. Architect fresh checks: `cargo test --test confine` 283 passed, clippy `-D warnings`, `cargo fmt --check`, `git diff --check` clean, zero suppressions added, every removed string literal still present. Change tags: all `engineering` (the line-4 loop and line-126 and 325 slices make failures readable and the line-126 pin is stricter; the ten tests each name one scenario).
