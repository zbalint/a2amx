# Spec 3j119: team parse-error tests split into named tests with one shared `parse_error`

## 0. Status

LOCKED. Context `a2amx-team-parse-errors-3j119-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `5ee4c12` (spec 3j118).

Scope (may edit): `tests/team/reset_and_validation.rs`, `tests/team/parse_and_guards.rs` (its private `parse_error` moves out), `tests/team/main.rs` (receives `parse_error`, whose panic text gains the input).

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, `tests/common/`, every other test file, `team_up_forwards_reset_configuration_and_consent` and the other tests of `reset_and_validation.rs`.

Public test seam, unchanged: `team::parse(text, dir, is_global)`. Behavior-preserving test refactor: every case keeps its input text, directory and expected error string. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j118/findings.tsv` (383 findings): two Large Method rows in `tests/team/reset_and_validation.rs`, both teams-file parse-error tables with a few off-table assertions after them.

- `merge_confine_check_precedence_and_disabled_shortcut_are_exact` (line 163, 95 lines): a 12-row table of `(label, team text, expected error)` run through one loop, then two scenarios the table does not express: a session's `default_hides = true` overrides the team's `false`, and a disabled team `[confine]` returns before the 64-write limit. Five of the table rows ("C7 sees X alone": hide, unhide, grants, keep_env, default_hides) differ only in the option line and share one expected string.
- `allow_agents_and_references_characterize_exact_errors` (line 263, 128 lines): a 7-row `allow_agents` entry table; the repeated-entry error; the 16-entry limit (accepted) and the 17-entry case (two errors, private team and entry count); the reserved `a2amx/daemon` entry; a 3-row `watch` reference table; the reserved `watch = ['a2amx/daemon']` error. Three different behaviors under one name.

Both call `team::parse(text, dir, false).unwrap_err().to_string()` through 8 hand-written error extractions (`expect_err` at 241 and 298, `unwrap_err` at 304, 333, 345, 356, 379, 391), while `tests/team/parse_and_guards.rs:12` already has a private `parse_error(text, dir) -> String` with 13 call sites. The sibling `validation_errors.rs:3` `assert_validation_error(label, text, expected)` is not reused: it matches with `contains`, is fixed to `/work/demo`, and these tests need exact equality in two directories.

Alternatives rejected: leaving each as one test with a longer table (the row stays; the behaviors are different); moving the daemon-reserved case into the entry table (its directory is `/work/demo`, the table's `/work/a2amx`; folding them would change an input); a generic `assert_parse_errors(cases)` taking a table (it would hide which case failed behind one more indirection for two callers); a shared helper for the comma-joined `(0..N).map(format!).join(", ")` lists (written four times here and three more times in `team_config.rs` and `parse_sessions.rs` with different quotes: a half-adopted pass-through, left as is).

## 2. Target shape

1. `tests/team/main.rs`: `fn parse_error(text: &str, dir: &str) -> String` moves here (private, visible to the child modules through `use super::*`, as `run_binary` is). One change: the panic text becomes `expected parse error for {dir}: {text}`, so a table loop whose case unexpectedly parses names the input (the failure a mutant produces). It is removed from `parse_and_guards.rs`; its 13 call sites there need no edit.
2. `tests/team/reset_and_validation.rs`, replacing `merge_confine_check_precedence_and_disabled_shortcut_are_exact`:
   - `confine_checks_run_in_their_documented_order`: the table minus the five "C7 sees X alone" rows (seven rows; labels and strings unchanged), through `parse_error` with `assert_eq!(.., expected, "{label}")`;
   - `disabled_session_confine_rejects_each_option_alone`: a loop over the five option lines `hide = ['/x']`, `unhide = ['/x']`, `grants = ['snap']`, `keep_env = ['A']`, `default_hides = false`, one parse per option (never all in one text), each text `format!("[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nenabled = false\n{option}")` at dir `/work/demo`, all expecting the one `C7` string; the `assert_eq!` message is the option line, and `parse_error`'s panic carries the text on the unexpected-`Ok` path. The five old table labels are not kept as strings;
   - `session_default_hides_overrides_the_teams`: the `both` text and the `!no_default_hides` assertion;
   - `disabled_team_confine_returns_before_the_write_limit`: the `disabled_team` text with the 65 writes and `confine == None`.
   `many_writes` is built inline in each test that needs it (the order test and the last test), `many_grants` only in the order test; the inline `(0..N).map(format!).collect::<Vec<_>>().join(", ")` chains stay.
3. `tests/team/reset_and_validation.rs`, replacing `allow_agents_and_references_characterize_exact_errors`:
   - `allow_agents_entries_are_rejected_with_exact_errors`: the 7-row table (dir `/work/a2amx`) and the repeated-entry error;
   - `allow_agents_needs_a_private_team_and_at_most_sixteen_entries`: the 16-entry `is_ok`, the 17-entry `private = false` error and the 17-entry count error (the 17 entries are invalid names, so it also pins that the private and count checks come before entry validation);
   - `allow_agents_rejects_the_reserved_daemon_entry`: the `a2amx/daemon` text at dir `/work/demo`;
   - `watch_references_reject_bad_and_reserved_names`: the 3-row table (dir `/work/demo`, session `architect`) and the `a2amx/daemon` watch error.
4. All 8 error-extraction sites listed in section 1 use `parse_error`; sites that assert `is_ok` or inspect the parsed sessions keep `team::parse`. Test 3's `team::parse(.., Path::new("/work/demo"), false)` becomes `parse_error(text, "/work/demo")`.
5. No assertion is removed, weakened or merged except the five labelled rows, which become one loop over the same inputs with the same expected string (see 2); no `#[allow]`, `NOSONAR` or `nosemgrep` is added.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at `reset_and_validation.rs:163` (95) and `:263` (128) | `findings.tsv` | probed |
| 2 | `parse_error` is private in `parse_and_guards.rs:12` with 13 call sites (lines 97, 333, 339, 374, 380, 390, 398, 406, 417, 425, 435, 446, 454), all in that file; no `parse_error` or `quoted_entries` elsewhere in `tests/` or `src/` | `rg -n "parse_error" tests/team` | probed |
| 3 | `use super::*` in child modules reaches private items of `main.rs` (`run_binary` is used that way) | `tests/team/*.rs` | read |
| 4 | `tests/team` runs 154 tests; `reset_and_validation.rs` has 4, `parse_and_guards.rs` 29 | `cargo test --test team -- --list`, `rg -c` | probed |
| 5 | `team::parse(text, dir, false)` is the form at every site | the two tests | read |
| 6 | the old test names occur only in the test file and in past specs 3gp (line 53) and 3j62 (line 134), both review records | `rg -n` over `docs tests` | probed |
| 7 | the C7 expected string is identical in all five "sees X alone" rows | `reset_and_validation.rs:207-231` (lines 210, 215, 220, 225, 230; also equal to the C7-precedes-C9 row at 205) | read |
| 8 | the known flaky test of this file is `team_up_forwards_reset_configuration_and_consent`, untouched | `docs/backlog.md:72` | read |

## 4. Out of scope

`parse_sessions.rs:103` `parse_rejects_invalid_session_agent_allow_entries` is a weaker `contains`-only duplicate of the allow_agents table (backlog candidate, not changed here). Other `tests/team` files and rows (`dry_run.rs`, `lifecycle.rs`, `team_config.rs`, `team_file_lookup.rs`, `plan_and_status.rs`; their own Large Method and Duplication rows); the Low Cohesion rows; `src/`.

## 5. Acceptance

- `cargo test --test team` passes twice (154 to 160: each test splits into four, +3 each; count from `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn parse_error" tests` finds exactly one definition, in `tests/team/main.rs`; `rg -n "fn merge_confine_check_precedence_and_disabled_shortcut_are_exact|fn allow_agents_and_references_characterize_exact_errors" tests` finds nothing.
- Every expected string and input text of the old tests is present in the new ones (architect compares from `git diff -U0`); the five folded rows lose only their labels.
- Whole-tree scan against `target/scratch/cand-3j118`: both Large Method rows cleared, nothing added (the architect runs it).
- Tester mutation pass in a scratch snapshot: `src/team/` validation mutated (the C-check order swapped for two neighbours; C7 not seeing one of the five options; session `default_hides` not winning; the disabled team no longer returning before the write limit; the allow_agents limit 16 changed to 17; the private-team check dropped; the reserved daemon name check dropped for allow and for watch; one of the three invalid watch names accepted), plus mutants the spec does not name; the tester names the killing test for each and classifies survivors.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity (Gemini Helium Medium); tester OMP openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0. Fix rounds after the first implementation: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft | architect | proposed `quoted_entries` helper: a half-adopted pass-through (the same list pattern lives at 3 other sites with other quotes) and its name said it quoted when the caller does | consultant recommended dropping it; dropped (`cs-driven` temptation avoided) |
| draft review | consultant | the shared `parse_error` panic named only the directory, so an unexpected `Ok` in a table loop (what a mutant produces) no longer said which row failed | panic text now `expected parse error for {dir}: {text}`; tester probe confirmed the text names the option |
| draft review | consultant | acceptance arithmetic wrong (+1 for the first split instead of +3), site counts off by one (7 vs 8 extractions, 14 vs 13 callers), claim 7 anchor wrong (212-246 vs 207-231), claim 6 named the wrong past specs | all fixed before lock |
| draft review | consultant | the folded five-row loop had no exact format string; one test name hid the private-before-validation pin | format string written into 2.2; test renamed `allow_agents_needs_a_private_team_and_at_most_sixteen_entries` |
| draft review | consultant | the sibling `assert_validation_error` helper was not named as rejected | one line added to section 1 |
| tester pass | tester | survivor: the enabled-path write-list limit `>` to `>=` (exact 64 entries accepted) is not pinned; existing tests cover 65 and the disabled shortcut only | pre-existing gap in committed code, not this diff; ledger row; to be closed by a named pin in the next `team_config.rs` spec |
| tester pass | tester | aborted `cargo-mutants` bulk run compiled into `target/scratch/3j117` and the tester deleted that 11G scratch dir it could not prove it owned | gitignored scratch only, nothing lost; asked to leave unowned dirs and report the disk issue instead |

Times: consultant about 7 min, developer about 12 min over 1 round, tester about 55 min. Scan 383 to 381: Large Method -2 (`reset_and_validation.rs`), nothing added. Tests 154 to 160 in `tests/team`. Mutants: 21 required and 6 further production mutants, 26 killed, 1 gap survivor (above), 1 vacuity probe. All changes `engineering`: each of the two tests pinned three or four different behaviors, the five-row fold states one intent, and `parse_error` is now the one extraction helper. Fresh architect checks: `cargo test --test team` 160 passed, clippy and fmt clean, no suppressions, every expected string present in the diff.
