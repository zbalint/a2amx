# Spec 3j71: status bar and team line tests share named helpers, the hold test splits by behavior

## 0. Status

LOCKED. Context id `a2amx-status-tests-3j71-2026-12-15`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `6058e3f`. Test-only (no `src/` change).

Scope (may be edited): `tests/status.rs`, `tests/status_layout.rs`, `tests/common/status_layout.rs`.
Does not touch: `src/`, `tests/attach_model/`, `tests/daemon/status_reporting.rs` (both also call `status::render`; their findings are separate), `docs/verification-debt.md` (the architect records any survivor), CodeScene config.

## 1. Why

CodeScene findings at `6058e3f` (baseline `target/scratch/base-3j70`, 675 total): 16 in `tests/status.rs` (807 lines, 23 tests) and 5 in `tests/status_layout.rs` (437 lines, 11 tests); both files drive the pure `a2amx::status` renderers (`render`, `render_team_line`, `render_team_rule`) with no daemon and no files. The findings are Large Assertion Blocks at 10 functions of `status.rs` (lines 13, 135, 295, 443, 478, 521, 660, 676, 689, 797), Large Method at 295 (76 lines), Complex Method at 94 (cc 10), two Complex Conditional at 123 and 126, Duplicated Assertion Blocks and Low Cohesion at line 1; and in `status_layout.rs` Code Duplication at 230, 348, 392 and 416 and Large Method at 274 (71 lines).

Read in the files:
- `visible(&status::render(&status::StatusBar::new(<name>, Some(&info), 2), <cols>, 24))` is written 19 times in `status.rs` and 10 times in `status_layout.rs` with prefix 2 and rows 24, four to seven lines each after rustfmt; the two prefix tests (`status.rs:579`, `status_layout.rs:143`, 2 calls each) pass a prefix variable and the row tests at 660 and 644 pass other rows, so they keep calling `render` directly. One named helper reads better and is the shape the findings point at.
- The fully loaded remote status (remote active with gateway, one pending, hold `human_draft`, confined) is built by hand five times: `status.rs` 65-72, 95-102, 136-143, 171-178 and `status_layout.rs` 116-123 (the first two use the address `agent-plan@host-a`, the other three `a@h`; the bar name argument differs too, `agent-plan` against `a@h`, so `bar_text` takes the name separately).
- Every `TeamRegion { first_col, last_col, target }` literal is six lines; `status_layout.rs` writes 26 of them, `status.rs` three.
- The styled-bar byte assertions in `status.rs` (342, 358, 526, 534, 540, 611, 621, 629, 636: nine) all have the form `PRE + "─" x n + BAR + body + POST`.
- `held_alert_keeps_priority_and_only_hints_releasable_holds` (`status.rs:295-373`) is three behaviors under one name (spec 3hd's "do not restructure that test" was about its own characterization pass; this spec takes it back on purpose): which parts survive while held (E7-E9), the clipped name spans (E10-E11, B5), and a hold that `r` does not release (E12).
- Three tests in `status_layout.rs` assert the same 46-column line: `fit_members_drops_last_non_current_member` (`:230-272`), `overflow_suffix_has_picker_region` (`:348-389`) and the first half of `fit_members_suffix_boundary_is_exact` (`:274-345`): the same members, `render_team_line("b", "dev", &members, 46)`, the same bytes and the same five regions. The first two are the "Code Duplication" at 230 and 348; the third test contains both and adds the 45-column half.
- The CodeScene rule is not a per-function count of assertions here. Probed with `cs check --file-name tests/status.rs` on slices of the file: each test alone gives no finding; with tests 1 to 9 there is none; adding test 10 (the 295 test) flags 13, 135 and 295 together, and within that 10-test slice removing any one of those three clears all three, but in the full file deleting the 295 test leaves 13, 135 and the others flagged (consultant rerun); a function with a single `assert_eq!` (797 with its second assert deleted) stays flagged and a function with two asserts (13) is flagged. The rule is relative to the file, not a per-function run count. The architect therefore does not predict which findings clear; the spec changes what a reader would change (duplication, a mixed-behavior test, a hand-written loop) and the architect measures afterwards, rule and function by hand, and reports which findings stayed.

Alternatives rejected: a test fixture macro (the helpers are plain functions in the file's existing `#[path]` module); a table-driven loop over the whole bar (each row would need its own state mutation, which the tests express as ordered steps); merging the two files (they are split on purpose by spec 3hd, `status.rs` was over the 1,000-line goal); moving the `TeamRegion` builder into `src/` (a test convenience, not production API); keeping the two duplicate 46-column tests (exact copies of a third test's first half, kept alive only by their names); a `four_members()` fixture for the one remaining user of the array (a single caller).

## 2. Target shape

### 2.1 `tests/common/status_layout.rs` (52 lines; the module both test crates include with `#[path]`)

Three new functions next to `info`, `visible` and `team_member`. Each is used by both test crates (an unused function in one crate would be a `dead_code` warning, a failure under `-D warnings`).
- `bar_text(name: &str, info: &StatusInfo, cols: u16) -> String`: `visible(&status::render(&status::StatusBar::new(name, Some(info), 2), cols, 24))`. Prefix 2 and 24 rows are the values every flagged call uses. The prefix tests and the row tests call `render` directly as now.
- `full_remote_status(address: &str) -> StatusInfo`: `info(address)` with `remote = Some(RemoteStatus { lease: Active, gateway: true })`, `pending = 1`, `hold = Some("human_draft")`, `confined = true`.
- `region(first_col: u16, last_col: u16, target: TeamTarget) -> TeamRegion`. `TeamTarget::Picker` and `TeamTarget::Session("a".into())` stay at the call site (the session id is part of what each test pins).
`status_layout.rs` and `status.rs` import them in their existing `use status_layout_helpers::{..}` line. No other helper moves into common.

### 2.2 `tests/status.rs`

1. Every `visible(&status::render(&status::StatusBar::new(N, Some(&I), 2), C, 24))` becomes `bar_text(N, &I, C)` (19 sites; the developer finds them with `rg -n "status::render\(" tests/status.rs`; the byte-exact comparisons and the prefix, row and `None` ones stay as written).
2. The four hand-built fully loaded statuses become `full_remote_status("agent-plan@host-a")` or `full_remote_status("a@h")`; the address argument keeps each test's value. `remote_status_cells_have_locked_text_colors_and_priority` keeps the loop's per-row `status.remote` setup and uses `full_remote_status` only for the part after the loop.
3. `remote_status_shrinks_before_confined_after_hint_and_pending` (94-133): the three `Option` captures and the loop with the `is_none() && ..` conditions become three assertions of the form `assert!((2..=120).any(|cols| <condition on bar_text("agent-plan", &status, cols)>), "<which drop never happens>")` (not `find(..).is_some()`, which is clippy `search_is_some`). The three conditions are exactly the old ones (no `pending` in the text; no `· ^B r` while `remote on` is shown; no `remote on` while `[confined]` is shown). The old captures were only checked with `is_some()`, so `any` over the widths is equivalent. The test asserts the same three facts and nothing new.
4. `held_alert_keeps_priority_and_only_hints_releasable_holds` splits into three tests, each building its own `StatusInfo` with `info("agent-plan@host-a")` (no shared helper: only the first needs the loaded fields): (a) `held_status_hides_activity_and_drops_pending_before_the_release_hint` (E7-E9, the 3-row table at 307-325; it sets activity working, harness claude, pending 2, the 92% and 42% quota and hold `human_draft`); (b) `held_status_clips_the_name_without_empty_bold_spans` (E10-E11 and B5, the four assertions at 331-362; `info` with only `hold = Some("human_draft")`, because lines 326-329 cleared pending, harness, activity and quota; as one table of `(cols, visible text, rule length, body)` built with `styled_bar`, item 5); (c) `a_hold_that_r_does_not_release_gets_no_release_hint` (E12, 363-372; `info` with only `hold = Some("channel_down")`: its expected text at 371 has no `claude` and no `pending`, so it needs the cleared state). The old name disappears. Each assertion keeps its expected value; the comments `E7-E9`, `E10-E11 and B5`, `E12` move with their assertions.
5. `styled_bar(rule_len: usize, body: &str) -> Vec<u8>` (local to `status.rs`, one responsibility: the byte form of a drawn bar, `PRE + "─" x rule_len + BAR + body + POST`) replaces the nine `format!("{PRE}{}{BAR}...{POST}", "─".repeat(n), ..).as_bytes()` forms at 342, 358, 526, 534, 540, 611, 621, 629 and 636. It is used by at least three tests; the developer keeps `PRE`, `BAR`, `POST` as they are.
6. `activity_dot_states_cover_starting_resetting_and_precedence` (443-475): the three `windows(..).any(..)` byte searches become one `String::from_utf8_lossy(&bytes).contains(color)` form (as `team_line_dot_states_cover_held_starting_exited_and_unknown` already does); the three states stay in one test in the same order, and the text pin keeps `visible(&bytes)` on the same rendered frame (no second render).
7. `team_line_dot_states_cover_held_starting_exited_and_unknown` (478-518): the four `TeamMember` literals become `TeamMember { held: .., starting: .., ..team_member(id, name, activity, exited) }`; the four `assert!(String::from_utf8_lossy(&bytes).contains(..))` become one loop over `[(expected, label)]` with a message naming the label; the table keeps the four full expected literals (`\x1b[38;5;203m●\x1b[38;5;252m held` and its three siblings), not a rebuilt `format!`.
8. `styled_bar_bytes_restore_cursor_and_foreground` (521-576): B1-B3 and B4 stay in one test unless the developer finds the test reads clearly as two; if it splits, the names say B1-B3 (bytes) and B4 (dot and quota spans), each with fresh state. The multi-line `format!` at 534 uses `styled_bar`.
9. `separator_reserves_a_row_only_above_three_rows` (660), `team_rule_draws_clears_and_skips_narrow_terminals` (676) and `team_line_clears_empty_members_and_rejects_narrow_columns` (797): unchanged unless step 1 to 5 apply; they are measured, not contorted.
10. `team_line_matches_the_locked_worked_example` (689) and `team_line_truncates_names_and_preserves_current_member_on_overflow` (731): the three `TeamRegion` literals at 711-725 use `region`; the three 7-line `render_team_line` calls at 737-775 use a local `team_line_text(team: &str, name: &str) -> String` (one responsibility: the lossy text of a one-member line at width 80; it replaces three copies of a 12-line call and its `String::from_utf8_lossy`).

### 2.3 `tests/status_layout.rs`

1. Every `visible(&status::render(&status::StatusBar::new(N, Some(&I), 2), C, 24))` becomes `bar_text(N, &I, C)` (10 sites). The two prefix loops (143-169) keep `status::StatusBar::new(.., prefix)`.
2. The hand-built status in `hold_and_fixed_cells_preserve_width_boundaries` becomes `full_remote_status("a@h")`.
3. Every `status::TeamRegion { first_col, last_col, target }` literal becomes `region(first, last, target)` (26 sites at base, 21 after item 4; the developer finds them with `rg -n "TeamRegion" tests/status_layout.rs`).
4. `fit_members_drops_last_non_current_member` and `overflow_suffix_has_picker_region` are deleted. Each asserts exactly what the first half of `fit_members_suffix_boundary_is_exact` asserts at 46 columns (section 1); no mutant can tell the three apart, and the kept test pins the same fact next to its 45-column neighbor. The kept name stays.
5. `fit_members_suffix_boundary_is_exact` (274-345) keeps both halves unchanged apart from `region`; its `members` array stays local (it is the only test left that uses it).

### 2.4 Test names and count

`cargo test --test status -- --list` lists 25 tests (23 before: 22 unchanged names, 1 removed, 3 added) and `--test status_layout` 9 (11 before: 9 unchanged names, 2 removed), unless item 2.2.8 splits one more.

## 3. Out of scope

`src/status/`; `tests/attach_model/` and `tests/daemon/status_reporting.rs`; any new behavior pin (no new test except the three split halves of 2.2.4); weakening or reordering an assertion; merging the two files; changing `info`, `visible` or `team_member` in common.

## 4. Acceptance

Developer, re-run by the architect: `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `git diff --check`; `cargo test --test status --test status_layout` (25 and 9 pass); full `cargo test` (rerun once for the known flake `attach_session::client_file_prefix_reaches_attached_session`). `git status --short` (after the architect commits this spec at lock) shows only ` M tests/status.rs`, ` M tests/status_layout.rs`, ` M tests/common/status_layout.rs`.

Name parity (tester and architect): the `fn` names after `#[test]` in `git show 6058e3f:tests/status.rs` and `:tests/status_layout.rs` against `cargo test --test <name> -- --list`: the sets differ only by the removed `held_alert...`, the two removed status_layout names and the added split names.

CodeScene (architect): `git add -A tests/status.rs tests/status_layout.rs tests/common/status_layout.rs`, `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out target/scratch/3j71-cand --index`, `git restore --staged .`, then `compare target/scratch/base-3j70 target/scratch/3j71-cand`. Same paths, so the compare keys hold. Expected: the total falls and no new rule and function pair appears; which of the 21 findings clear is reported, not promised (section 1). Findings that stay are judged one by one and recorded.

Mutation (tester, scratch snapshot, in-process tests, no daemon, no path that re-executes the binary; all mutants isolated): production mutants of `src/status/bar.rs` and `src/status/team_line.rs` for the behaviors the 34 tests pin, each naming its killing test and, for any survivor, rerun on `6058e3f` to say whether it is pre-existing (a pre-existing gap is closed in this candidate as a numbered amendment): the drop order of the parts and each boundary (`width - 1` fit, `pending` before the remote cell), remote cell texts and colors, the release-hint prefix range 1 to 26 and the releasable reasons, the control-character replacement, the row thresholds (below 2, 3, 4), the activity and team dot states and their precedence, name and team truncation (16 characters, `…`), the `+N` suffix and the region columns, the narrow-width guards (`cols < 2`). Helper mutants classified: `bar_text` ignoring `cols` or the name, `full_remote_status` dropping each of its four fields, `region` swapping first and last or ignoring the target, `styled_bar` ignoring the rule length. A helper mutant that survives because no test shows a mismatch is test-code, not a gap. The architect also checks that deleting the two duplicates loses no kill: every mutant they killed is killed by `fit_members_suffix_boundary_is_exact` (they assert its 46-column half).

## 5. Claims table

| Claim | Where | How |
| --- | --- | --- |
| `tests/status.rs` has 807 lines and 23 tests; `status_layout.rs` 437 and 11; the common module 52 | `wc -l`, `grep -c "#\[test\]"` | read |
| Findings per file and line | `target/scratch/base-3j70/findings.tsv` | read |
| `visible(&status::render(&status::StatusBar::new(..., 2), ..., 24))` count 19 and 10 (plus 2 + 2 with a prefix variable) | the two files | probed with a regex script |
| `overflow_suffix_has_picker_region` and `fit_members_drops_last_non_current_member` are identical, and the 46-column half of `fit_members_suffix_boundary_is_exact` repeats both | `status_layout.rs:230-272`, `:274-345`, `:348-389` | read (consultant confirmed) |
| Large Assertion Blocks depends on the whole file | `cs check` on slices | probed |
| `StatusBar::new(&str, Option<&StatusInfo>, u8)`, `render(&StatusBar, u16, u16) -> Vec<u8>`, `TeamRegion { first_col: u16, last_col: u16, target }` | `src/status/bar.rs:27-40,161`, `src/status/team_line.rs:10-14` | read |
| Only `tests/status.rs` and `tests/status_layout.rs` include `common/status_layout.rs` | `rg status_layout tests` | probed |

## Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5 (draft review only); developer Gemini 4 Hydrogen (Medium), no advisor; tester gpt-5.6-luna (its advisor model is not exposed by the harness).

BLOCKED/amend cycles: 0 spec BLOCKED and 0 amendments. The tester ran inside the exact cap the ASSIGN named (soft limit 249 at its start, applied 239, hard 315, jobs 2, test threads 2), with no stop on the process bound.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The probe sentence said removing any one of three tests clears all three Large Assertion Blocks findings. The architect had generalised it from a 10-test slice; on the full file deleting the third test leaves the others flagged | Section 1 rewritten: the finding is relative to the whole file, no per-finding promise; the architect measures afterwards by rule and function |
| Draft review | consultant | Item 3 used `find(..).is_some()`, which clippy `search_is_some` rejects under `-D warnings` | Changed to `any` |
| Draft review | consultant | `held_working_info` was a single-caller helper, and its description of the cleared state (lines 326-329) was wrong | Helper removed; sub-tests (b) and (c) use `info(..)` with only `hold` set |
| Draft review | consultant | A ninth `styled_bar` site at `tests/status.rs:611` was missing | Added to the site list |
| Draft review | consultant | Region literal counts were wrong (26 at base, 21 after the deletion); a second render in 2.2.6 was stated that does not exist; spec 3hd's note not to restructure the 2.2.8 test was not carried | Counts and wording fixed; item 2.2.8 left whole |
| Draft review | consultant | The spec was not committed at lock | Committed as `5af7b54` before the ASSIGN |
| Pre-lock | architect | The first draft's counts were recalled (23 visible-render sites, 8 tests in `status_layout.rs`); the files have 19 and 10 sites and 11 tests | Recounted with a regex script before the consultant saw it |
| Architect review | architect | `styled_bar` sat above the `PRE`, `BAR` and `POST` constants it uses | Moved below them (name and body unchanged); `cargo fmt --check` clean |
| Architect review | architect | `compare` listed two "added" findings in `tests/common/status_layout.rs` (Bumpy Road Ahead and Deep Nested Complexity in `visible`) | Not new: the baseline scan has both rows (line 21) and the candidate has them at line 22 because the three new helpers sit above `visible`; `compare` lists a moved finding as added (as in spec 3j70). `visible` is unedited |
| Architect review | architect | The developer's full-suite total (77 suites, 2123 passed) differs from the architect's (75 suites, 2089 passed, 0 failed, 3 ignored) | The architect's count is the sum of the `test result` lines of its own log; the developer's method was not recorded; both report 0 failed |
| Tester pass | tester | The first runner had syntax, pattern and setup errors, and one base compile timed out | Corrected and rerun before any row was credited; the accepted rows come from valid runs |

Surviving mutants: none. All 29 tester mutants were killed (13 in `src/status/bar.rs`, 7 in `src/status/team_line.rs`, 9 helper mutants): `bar_text` ignoring `cols` or the name, `full_remote_status` dropping each of its four fields, `region` swapping its bounds or ignoring the target, `styled_bar` ignoring the rule length. The suffix boundary mutants (`+N` off by one, region last column +1, the member region target) were killed by the retained `fit_members_suffix_boundary_is_exact`, so deleting the two duplicate 46-column tests loses no kill; the base duplicates killed the same three. No debt entry.

Final checks (architect, final tree): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `git diff --check` clean; three architect mutants on the checkout restored by checksum (hint prefix range `1..=26` to `0..=26`; the gateway-off remote color; the name clip `take(15)` to `take(14)`) killed by `release_hint_respects_prefix_range_and_each_releasable_reason`, `remote_status_cells_have_locked_text_colors_and_priority` and `team_line_truncates_names_and_preserves_current_member_on_overflow`; `cargo test --test status --test status_layout` 25 and 9 pass with 22 and 9 old names unchanged, 3 removed and 3 added; full `cargo test` rc 0 (75 suites, 2089 passed, 0 failed, 3 ignored, no flake).

CodeScene (`--index` scan against the 675 baseline): total 675 to 667, tests 623 to 615. `tests/status.rs`: Complex Conditional 2 to 0, Complex Method 1 to 0, Large Method 1 to 0, Large Assertion Blocks 10 to 9 (the flagged tests at 17, 83, 109, 338, 397, 532, 548, 561 and 634 stay: the rule is relative to the whole file and these are state checks, each with its own expected values); Duplicated Assertion Blocks and Low Cohesion stay. `tests/status_layout.rs`: Code Duplication 4 to 2 (at 188 and 204, `region_at_terminal_width_is_one_column` and `team_and_member_control_characters_are_sanitized`, which share a one-member setup and a render call; left as separate named behaviors), Large Method 1 to 0. No new rule and function pair.

Change tags: `engineering` for `bar_text`, `full_remote_status`, `region` (each removes a repeated 4-line literal or a repeated render call), the three-way split of the hold test (three named behaviors), `styled_bar` (nine repeated byte sequences), the dot-state `from_utf8_lossy` form, the struct-update `team_member`, `team_line_text`, and the deletion of the two duplicate 46-column tests (identical to a half of `fit_members_suffix_boundary_is_exact`); no `cs-driven` change.
