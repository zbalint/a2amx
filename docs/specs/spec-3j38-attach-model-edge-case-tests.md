# Spec 3j38: the catch-all `tester_survivor_guards_and_mouse_edge_cases` becomes ten named tests

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j38-2026-12-09`. Location: main checkout, branch `develop`, from the commit
that holds this spec (after 3j37, `05ac47d`).

Scope (edit): `tests/attach_model/mouse.rs` (delete one test, add seven), `tests/attach_model/viewer_mode.rs` (add
two), `tests/attach_model/switching.rs` (add one). Does not touch: `src/`, `Cargo.toml`, `CHANGELOG.md`,
`tests/attach_model/main.rs` and the other modules, any other test, `docs/` (the architect appends the review record
and updates the candidates document at acceptance). No assertion, helper or production behaviour changes: each
scenario keeps its statements and expected values, and only its container changes. Public seam unchanged:
`cargo test --test attach_model`.

## 1. Why

`tester_survivor_guards_and_mouse_edge_cases` (`tests/attach_model/mouse.rs:309`, 231 lines, 212 code lines as CodeScene
counts them, seven Large Assertion Blocks) is a list of ten independent scenarios under numbered comments, each on its own `Model`. The
name says where it came from (a mutation survivor of an earlier spec), not what it pins; a failure names the whole
list, not the broken rule; three scenarios are not about the mouse at all (two viewer idle scenarios, one picker
attach). It was written to kill specific mutants of `src/attach/model.rs`, so each scenario is exactly one named
rule, and the comments already say which. Splitting by the existing model boundaries is a pure restructuring: each
new test is one `let mut model = ...` block with its assertions, named for its rule, and placed in its subject's
module. The next specs deal with the other large tests and the duplicated assertions.

Alternatives rejected: (a) leave it and add the findings to the false-positive list: a 212-line list of ten checks
is the Large Method finding in earnest, not a false positive; (b) one test per assertion: the scenarios are small
state sequences (press, then release) and the assertions of one scenario share the model state, so a test per
assertion would repeat setup and weaken what the sequence proves; (c) a table-driven test: the scenarios share no
shape except `Model` and `Step`; a table of closures would hide the rule each one pins; (d) merge this with the
other large tests in the same spec: `step_guards_pass_through_segmentation_and_mode_dispatch` and
`mouse_report_and_wheel_branches_are_exact` mix more subjects and need their own design read (3j39, 3j40).

## 2. Claims about the existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The test is at `tests/attach_model/mouse.rs:308-539` (`#[test]` at 308, `fn` at 309, closing brace at 539), 231 lines, 212 without blank and comment lines, with the numbered comments 1, 2, 3, 4, 6, 7, 8, 9, 11 (5 and 10 are absent) | file read 2026-12-09 | read |
| Each scenario builds its own `Model` (nine `let mut ... = test_model(...)` or `Model::new(...)` statements, scenario 1 has two); no model is reused across scenarios | `mouse.rs:314`, `:333`, `:348`, `:372`, `:387`, `:412`, `:430`, `:447`, `:464`, `:508` | read |
| Only `t0` (`let t0 = Instant::now();`, `:310`) is shared state, and it is read-only | `mouse.rs:310` | read |
| The scenario comments name the guard each one pins: `handle_step_mouse_report` live guard (1), `viewer_decorations_visible` (2, 3), `claimed_release` take (4), `claimed_release` viewer guard (6), `mouse_mode_toggle` prefix (7), `scan_session_mouse` stride (8), picker `Attach(other)` clears the press (9), `button == 0` guards (11) | `mouse.rs:312-507` against `src/attach/model.rs:224,414,662-663,675,701,732,786,795` | read |
| Nothing else refers to the test by name | `rg -n tester_survivor --glob '!target' .` finds only `mouse.rs:309` and the specs 3j37 and 3j38 (no script, workflow or other test) | probed |

## 3. The ten tests

Split at each model boundary. A new test is `#[test]`, `fn <name>() {`, `let t0 = Instant::now();`, the scenario's
statements in their old order and unchanged (assertions, literals, `let _ =` statements, the `Model::new` long form in
scenario 2), `}`. The scenario's comment stays above its first statement without its number, as the reason (the
comment text itself is not edited). Scenario 1 has a two-line comment (`mouse.rs:312-313`): line 312 stays above its
first model (the trailing `;` becomes `.`) and line 313, which describes the second model, moves above it. Blank lines between statements follow the old text. The tests go at the end of
their module in the order below (the old test is deleted from `mouse.rs`; the new `mouse.rs` tests come in the old
scenario order; `fmt` decides final whitespace).

| Old scenario (`mouse.rs` lines) | New test | Module |
| --- | --- | --- |
| 1, first model `scroll_team` (312-332) | `wheel_in_scroll_mode_with_team_rows_scrolls_instead_of_claiming_the_row` | `mouse.rs` |
| 1, second model `top0_live` (333-345) | `wheel_release_in_live_mode_without_team_rows_enters_scroll_mode` | `mouse.rs` |
| 2 (347-369) | `viewer_idle_with_the_status_line_hidden_draws_no_decorations` | `viewer_mode.rs` |
| 3 (371-384) | `viewer_idle_while_the_picker_is_open_draws_no_decorations` | `viewer_mode.rs` |
| 4 (386-409) | `a_team_click_release_clears_the_press_so_a_second_release_does_nothing` | `mouse.rs` |
| 6 (411-427) | `a_viewer_does_not_forward_a_claimed_release_with_session_mouse_on` | `mouse.rs` |
| 7 (429-444) | `a_mouse_mode_toggle_needs_the_escape_bracket_question_prefix` | `mouse.rs` |
| 8 (446-461) | `a_mouse_mode_toggle_at_an_odd_offset_is_recognized` | `mouse.rs` |
| 9 (463-505) | `picker_attach_to_another_session_clears_a_pending_press` | `switching.rs` |
| 11 (507-538) | `only_button_zero_presses_are_remembered` | `mouse.rs` |

Scenario 1 is the one place with two models in one number; it becomes two tests because a test is one model. Scenario
11 stays one test: it pins one rule, that only button 0 records a press, over its two paths (steps 1 and 2 the grid
press, steps 3 and 4 the claimed press). Its steps could run on separate models, and a later spec may split them; this
one keeps the old sequence. The comment `// 11. Grid press and claimed press require button == 0.` keeps
its text without the number. Placement: each new test belongs to the module of the rule it pins (section 3 of spec
3j37): viewer idle decorations to `viewer_mode.rs`, the picker attach to `switching.rs`, the rest to `mouse.rs`.
Moving two tests out of `mouse.rs` leaves it with six tests of old plus seven new minus one: 12 tests. Belongs here.

Counts: the target goes from 27 to 36 tests (27 - 1 + 10). Per module: geometry 5, input 4, mouse 12, scroll 3,
switching 9, viewer_mode 3 = 36.

## 4. Order of effects

Edit-only; no filesystem side effect beyond the three files. Developer: write the new tests by cutting the old
statements with a script (no retyping), then delete the old test; leave everything unstaged. A rejected result leaves
only `target/scratch/3j38-dev/`, which the developer deletes.

## 5. Out of scope

Renaming other tests (the `survivor_*` tests, `step_guards...`), splitting the other large tests, merging duplicated
assertions, the five-argument `test_model`, the scenario-2 `Model::new` long form (a helper for a hidden status
viewport is a later design decision), any production change. Trust boundaries: none crossed (tests only).

## 6. Acceptance

All ten tests pass on the current code (contract tests, no red phase).

1. `cargo test --test attach_model` passes: 36 passed. `--list` shows the ten new names in the modules of section 3,
   no `tester_survivor_guards_and_mouse_edge_cases`, and the other 26 names unchanged. Judge: tester.
2. Statement identity: for the old test (`git show HEAD:tests/attach_model/mouse.rs`, lines 308-539, attribute to closing brace) and the ten
   new bodies, the multiset of non-blank lines differs only by: nine extra `let t0 = Instant::now();` lines; the
   ten `#[test]`, `fn ...() {` and closing `}` lines of the new tests against the one of each of the removed test; and
   the scenario comment lines, which differ from the old ones only by the dropped leading `N. `
   number (`// 1. granted_top > 0 ...` becomes `// granted_top > 0 ...`), the `;` to `.` change on that line, and the
   move of the second comment line of scenario 1 (`mouse.rs:313`) onto the second model; comment text is otherwise unchanged.
   Judge: tester lists the full diff; the architect reads it.
3. The rest of the three files is byte-identical to `HEAD` except for the added tests and the removed one (`git diff
   --stat` shows only those three files; `git diff -U0` hunks reviewed by the tester).
4. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
5. `cs check` of the three files: reported, not a gate. The old test's Large Method and Large Assertion Block
   findings are gone from `mouse.rs`.
6. `git status --short` shows ` M` for the three files only (plus this spec if untracked). Judge: architect.
7. The mutation pass below.

Mutation pass (tester, scratch snapshot, old layout from `git archive` of the commit holding this spec, new from the
checkout, bounded as spec 3j35 section 5 as amended by A2: `cargo test --no-run --test attach_model` under
`target/scratch/3j35-guard/memguard.sh 2000 256`, the binary run directly under `ulimit -v 3145728`, `ulimit -u` the
current thread count plus 300, `setsid timeout -k 5 120`, `--test-threads=2`, serial; after each mutant `touch` the
restored file and rebuild before the next baseline, because a restore with an old mtime made cargo reuse a mutant
binary in 3j37). Each mutation is applied with `sed` addressed to the stated line (`662s/.../.../`, never a global substitution: the
text of K6 also occurs at line 690), its `diff -u` shown and non-empty, in both layouts. For each mutant the old layout must fail
`tester_survivor_guards_and_mouse_edge_cases`, and the new layout must fail the new test of the table (the old test's
other failing tests stay failing in both layouts, and the new failing set may differ from the old only by replacing
the old test with the named new test(s)). None of the mutants loops without consuming input or touches a path that
re-executes the binary.

| Id | Line | Mutation | New test that must fail |
| --- | --- | --- | --- |
| K1a | 224 | `self.geometry.granted_top > 0 && self.mode.is_live()` becomes `self.geometry.granted_top > 0` | `wheel_in_scroll_mode_with_team_rows_scrolls_instead_of_claiming_the_row` |
| K1b | 224 | the same condition becomes `true && self.mode.is_live()` | `wheel_release_in_live_mode_without_team_rows_enters_scroll_mode` |
| K2 | 414 | delete `&& self.geometry.viewport.status_visible` | `viewer_idle_with_the_status_line_hidden_draws_no_decorations` |
| K3 | 414 | delete `&& self.mode.is_live()` | `viewer_idle_while_the_picker_is_open_draws_no_decorations` |
| K4 | 663 | `match self.mouse_press.take() {` becomes `match self.mouse_press {` | `a_team_click_release_clears_the_press_so_a_second_release_does_nothing` |
| K6 | 662 | delete `&& !self.viewer.is_viewer()` | `a_viewer_does_not_forward_a_claimed_release_with_session_mouse_on` |
| K7 | 795 | `if !bytes[offset..].starts_with(b"\x1b[?") {` becomes `if false {` | `a_mouse_mode_toggle_needs_the_escape_bracket_question_prefix` |
| K8 | 732 | `offset += 1;` becomes `offset += 2;` | `a_mouse_mode_toggle_at_an_odd_offset_is_recognized` |
| K9 | 786 | delete the line `self.mouse_press = None;` | `picker_attach_to_another_session_clears_a_pending_press` |
| K10 | 675 | `if claimed.button == 0 {` becomes `if true {` | `only_button_zero_presses_are_remembered` |
| K11 | 701 | `if report.button == 0 {` becomes `if true {` | `only_button_zero_presses_are_remembered` |

A mutant that the old test does not fail is a finding about the old test (a pre-existing gap): record it and classify
(equivalent, unobservable, no seam, gap) per `AGENTS.md`; if the old test already did not pin it, the new test is not
required to. What the spec does not say: whether a new test could pass for the wrong reason (a model reused after a
move). The tester checks that each new test builds its own model and shares nothing but `t0`.

## 7. Memory and process safety

As spec 3j37 section 7: every cargo run through `target/scratch/3j35-guard/memguard.sh 2000 256 <log> -- env
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 timeout -k 10 900 cargo ...`, one at a time;
the developer runs the attach_model target, clippy and fmt only; the architect runs the full suite under the guard
before the commit (or the pre-push Sonar gate does); scratch under `target/scratch/3j38-*`, deleted by its creator.

## 8. Pre-lock review record

Consultant review (report m_12255, 2026-12-09), all absorbed before the lock:

| # | Finding | Evidence | Resolution |
| --- | --- | --- | --- |
| 1 | The spec did not say where scenario 1's two-line comment goes: line 313 describes the second model | read, `mouse.rs:312-313` | line 312 stays on the first model, 313 moves to the second; both listed as allowed differences in acceptance 2 |
| 2 | False claim: scenario 11's two guards are "observable only through that sequence"; after step 2 the press is `None`, so steps 3 and 4 start from a fresh state | read, `src/attach/model.rs:663,675,701` | sentence replaced: one rule (only button 0 records a press) over two paths, kept as one test; a later spec may split it |
| 3 | Acceptance 2 compared lines 310-538, which exclude the `#[test]`, `fn` and closing brace it counts | read | range is 308-539 |
| 4 | "212 lines" is CodeScene's code-line count; the span is 231 | read | both stated |
| 5 | K6's text also occurs at `model.rs:690` | read | `sed` must address line 662 |
| 6 | Name of the first test hid the rule (scroll mode, wheel not claimed as a row-1 press) | read | renamed `wheel_in_scroll_mode_with_team_rows_scrolls_instead_of_claiming_the_row` |

The consultant traced all eleven mutants by reading: the old test fails each, exactly one new test fails each; `MousePress`
is `Clone, Copy`, so K4 compiles; nothing was executed, the tester's pass is the probe.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Six findings (section 8), among them one false claim in the draft (scenario 11 "observable only through that sequence"; its steps start from a fresh state), scenario 1's two-line comment unplaced, an acceptance line range that excluded the lines it counted | all absorbed before the lock | engineering |
| Implementation | developer | `cargo fmt --check` wanted the blank lines before the added closing braces removed | removed mechanically; blank lines are outside the line-multiset check | engineering |
| Tester pass | tester | Survivor S2 (new layout only): `claimed_release` at `src/attach/model.rs:664`, `Some(MousePress::Team) if claimed.row == 1` without the `claimed.row == 1` guard, passes all 36 tests; the old giant test did not pin it either | classified gap (observable, reachable, unpinned); not a regression of this spec; ledger row in `docs/verification-debt.md`; not on a security or message-delivery path | engineering |
| Architect review | architect | CodeScene file scores went down: `mouse.rs` 7.68 to 6.56, `switching.rs` 7.89 to 7.65, `viewer_mode.rs` 9.57 unchanged. The 212-line Large Method is gone, but mouse.rs goes from no Large Assertion Blocks entry to ten (seven of them on the new tests, the others on tests the spec did not touch, which CodeScene now flags because the file's other findings left), switching.rs from four to five, and the Duplicated Assertion Blocks entries remain (counts read from `cs check` on the 748a79f and the final files). The spec predicted the Large Method going away and did not look at the assertion findings | the split is clearer to read (ten named tests, one rule each) and the finding is recorded, not hidden; the remaining assertion-block and duplication findings in these files are the subject of the next spec on them (the `Step` and `Intent` expected-value literals are the cause) | engineering; the CodeScene result is worse, accepted as a step |

Tester pass: 27 tests before and 36 after, ten new names in the table's modules, old name absent, the other 26 unchanged; baselines 27/27 and 36/36 passed four times each; all eleven mutants K1a-K11 failed the old giant test in the old layout and exactly the one named test in the new layout, none other (K4 compiles because `MousePress` is `Copy`; K6 applied at line 662); every mutant build log showed a `Compiling a2amx` line and the restored source was touched. Line multiset of the old test (HEAD lines 308-539) against the ten new bodies: 200 lines against 200, the one difference the permitted `;` to `.` on scenario 1's comment.

Architect fresh checks: `cargo test --test attach_model` 36 passed under the memory guard; `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean; `git diff --check` clean; no suppression added; sorted statement multiset of the old test and the ten new tests identical apart from the nine extra `let t0` lines; `git diff` touches only the three assigned files and no hunk outside the removed test and the end of file appends.
