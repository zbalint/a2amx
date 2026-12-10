# Spec 3j39: `step_guards_pass_through_segmentation_and_mode_dispatch` becomes seven named tests

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j39-2026-12-10`. Location: main checkout, branch `develop`, from the commit
that holds this spec (after 3j38, `41bf76d`).

Scope (edit): `tests/attach_model/input.rs` only (delete one test, add seven). Does not touch: `src/`, `Cargo.toml`,
`CHANGELOG.md`, `tests/attach_model/main.rs` and the other modules, any other test, `docs/` (the architect appends the
review record at acceptance). No assertion, helper or production behaviour changes: each scenario keeps its statements
and expected values, and only its container changes. Public seam unchanged: `cargo test --test attach_model`.

## 1. Why

`step_guards_pass_through_segmentation_and_mode_dispatch` (`tests/attach_model/input.rs:61-214`, 154 lines, 136 code
lines as CodeScene counts them) is a list of seven scenarios under comments, each on its own `Model`. Its name lists
three subjects at once (pass-through, segmentation, mode dispatch) and says nothing a failure could use: a failure names
the whole list, not the rule that broke. Each scenario pins one guard of `Model::step` or `dispatch_mode`
(`src/attach/model.rs:188-258`), and the comments already say which. Splitting along the model boundaries is a pure
restructuring, the same move as 3j38: one `let mut model = ...` block with its assertions per test, named for its rule,
all in `input.rs` because every scenario drives `Model::step` with raw input bytes.

Two places have a state boundary that differs from the comment boundary (the lesson of the 3j38 review): the
"segment_end" scenario and the "Scroll mode consumes 1 byte per step" comment share `seg_model`, whose scroll mode is
entered by the wheel step just before, so they stay one test; and the picker scenario is one model whose steps
(mouse report swallowed, a non-lone escape ignored, a lone escape cancels) run in sequence on the open picker, so it
stays one test. Scenarios 1 to 3 share the local `after` (`Some(Duration::from_secs(10))`, line 64) as well as `t0`;
each of those tests gets its own `let after` line.

Alternatives rejected: (a) leave it and list it as a false positive: a 136-line list of seven checks is the Large
Method finding in earnest; (b) one test per assertion: the scenarios are short state sequences (a step, then a tick
that shows whether the timer was reset), so a test per assertion would weaken what the sequence proves; (c) split the
scroll and picker scenarios further: that would need extra setup statements, which this spec does not allow (see
section 3); (d) a table: the scenarios share no shape beyond `Model` and `Step`; (e) merge with
`mouse_report_and_wheel_branches_are_exact` (`mouse.rs:86`, 3j40): different file and subject.

## 2. Claims about the existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The test is at `tests/attach_model/input.rs:61-214` (`#[test]` at 61, `fn` at 62, closing brace at 214), 154 lines, with seven scenarios at lines 66-89, 91-114, 116-125, 127-136, 138-152, 154-183 and 185-213 | `input.rs` | read |
| Each scenario builds its own model (`test_model(...)` at 67, 92, 117, 128, 139 as `viewer_model`, 155 as `seg_model`, 187 as `picker_model`); only `t0` (line 63) and `after` (line 64) are shared, both read-only and used by scenarios 1 to 3 (`after`) | `input.rs:63-64,67,92,117,128,139,155,187` | read |
| Scenarios 6 and the "Scroll mode consumes 1 byte per step" check (176-183) share `seg_model`: the wheel step at 164 leaves it in scroll mode and `step(b"qk", 0, t0)` at 178 relies on that | `input.rs:155-183`; `model.rs:629-634` (`wheel_scroll_up` enters scroll mode) | read |
| The picker scenario is one model: `picker_opened` at 195, the mouse report at 197, the non-lone escape at 203-205, the lone escape at 207-213 | `input.rs:187-213` | read |
| The guards pinned are `step`'s `offset >= read.len()` return (`model.rs:189`), the `offset == 0 && !is_focus_report(read)` own-input call (195-196), `pass_through` (198-202), `segment_end` (209), `read == [0x1b]` (210), `handle_step_mouse_report`'s `start != offset` return (219), `dispatch_mode`'s Picker arm (238-244) and Scroll arm (245-251), and `handle_mouse_button`'s picker return (619-621) | `src/attach/model.rs` | read |
| Nothing else refers to the test by name | `rg -n step_guards_pass_through_segmentation_and_mode_dispatch --glob '!target' .` finds `input.rs:62` and the specs 3j37 and 3j38 only | probed |
| `input.rs` has 4 tests at `HEAD` and the target 36 (geometry 5, input 4, mouse 12, scroll 3, switching 9, viewer_mode 3) | `rg -c '^#\[test\]' tests/attach_model/*.rs` | probed |

## 3. The seven tests

Split at each model boundary. A new test is `#[test]`, `fn <name>() {`, `let t0 = Instant::now();` (tests 1 to 3 also
`let after = Some(Duration::from_secs(10));`), the scenario's statements in their old order and unchanged (assertions,
literals, `let _ =` statements), `}`. The scenario's comment stays above its first statement as it is (these comments
are not numbered, so none is edited). Blank lines between statements follow the old text. The tests go where the old
test was, in the old scenario order, and the old test is deleted; `fmt` decides final whitespace.

| Old scenario (`input.rs` lines) | New test |
| --- | --- |
| 1 (66-89): an empty read and an offset at the end consume nothing; the empty read does not reset the idle timer | `an_empty_read_or_an_offset_at_the_end_consumes_nothing_and_keeps_the_viewer_idle_timer` |
| 2 (91-114): a focus report at offset 0, and a later segment of a read, do not reset the idle timer | `a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer` |
| 3 (116-125): other input at offset 0 resets the idle timer | `other_input_at_offset_zero_resets_the_viewer_idle_timer` |
| 4 (127-136): live, session mouse on, no team rows: the raw report is forwarded | `a_live_mouse_report_is_forwarded_raw_when_the_session_has_mouse_mode_and_no_team_rows` |
| 5 (138-152): a viewer does not pass the report through, the wheel scrolls | `a_viewer_does_not_pass_mouse_reports_through_and_the_wheel_scrolls` |
| 6 (154-183): a segment ends at a later report; scroll mode then takes one byte a step | `a_segment_ends_at_a_later_mouse_report_and_scroll_mode_takes_one_byte_a_step` |
| 7 (185-213): in the picker a report is swallowed and only a lone escape cancels | `in_the_picker_a_mouse_report_is_swallowed_and_only_a_lone_escape_cancels` |

Total after: input 4 - 1 + 7 = 10; target 36 - 1 + 7 = 42.

## 4. Order of effects

Edit-only; no filesystem side effect beyond `tests/attach_model/input.rs`. Developer: write the new tests by cutting the
old statements with a script (no retyping), then delete the old test; leave everything unstaged. A rejected result
leaves only `target/scratch/3j39-dev/`, which the developer deletes.

## 5. Out of scope

Renaming other tests, splitting the other large tests (`mouse_report_and_wheel_branches_are_exact`, the switching and
viewer_mode Large Methods), merging duplicated assertions, the five-argument `test_model`, any production change.
Trust boundaries: none crossed (tests only).

## 6. Acceptance

All seven tests pass on the current code (contract tests, no red phase).

1. `cargo test --test attach_model` passes: 42 passed. `--list` shows the seven new names in `input::`, no
   `step_guards_pass_through_segmentation_and_mode_dispatch`, and the other 35 names unchanged. Judge: tester.
2. Statement identity: for the old test (`git show HEAD:tests/attach_model/input.rs`, lines 61-214, attribute to the
   closing brace) and the seven new bodies, the multiset of non-blank lines differs only by: six extra `let t0 =
   Instant::now();` lines, two extra `let after = Some(Duration::from_secs(10));` lines, and the seven `#[test]`, `fn
   ...() {` and closing `}` lines of the new tests (column-0 `}`; compared as exact text with indentation kept) against the one of
   each of the removed test. Comment lines are identical. Judge: tester lists the full diff; the architect reads it.
3. The rest of `input.rs` is byte-identical to `HEAD` except for the added tests and the removed one (`git diff
   --stat` shows only that file; `git diff -U0` hunks reviewed by the tester).
4. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
5. `cs check tests/attach_model/input.rs`: reported, not a gate. The Large Method of the old test is gone.
6. `git status --short` shows ` M tests/attach_model/input.rs` only (plus this spec if untracked). Judge: architect.
7. The mutation pass below.

Mutation pass (tester, scratch snapshot, old layout from `git archive` of the commit holding this spec, new from the
checkout, bounded as spec 3j35 section 5 as amended by A2 and 3j38 section 6: `cargo test --no-run --test
attach_model` under `target/scratch/3j35-guard/memguard.sh 2000 256`, the binary run directly under `ulimit -v
3145728`, `ulimit -u` the current thread count plus 300, `setsid timeout -k 5 120`, `--test-threads=2`, serial; after
each mutant `touch` the restored file and rebuild before the next baseline, and every mutant build log must show a
`Compiling a2amx` line). Each mutation is applied with `sed` addressed to the stated line of `src/attach/model.rs`
(`195s/.../.../`, never global), its `diff -u` shown and non-empty, in both layouts. For each mutant the old layout
must fail `step_guards_pass_through_segmentation_and_mode_dispatch`, and the new layout must fail the new test of the
table; other tests may also fail (they are listed). None of the mutants loops without consuming input or touches a path
that re-executes the binary.

| Id | Line | Mutation | New test that must fail |
| --- | --- | --- | --- |
| P1 | 189 | `if offset >= read.len() {` becomes `if offset > read.len() {` | `an_empty_read_or_an_offset_at_the_end_consumes_nothing_and_keeps_the_viewer_idle_timer` |
| P2 | 195 | `if offset == 0 && !is_focus_report(read) {` becomes `if true && !is_focus_report(read) {` | `a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer` |
| P3 | 195 | the same condition becomes `if offset == 0 {` | `a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer` |
| P4 | 196 | delete the line `self.viewer.own_input(now);` | `other_input_at_offset_zero_resets_the_viewer_idle_timer` |
| P5 | 202 | `let pass_through = live && session_mouse && self.geometry.granted_top == 0;` becomes `let pass_through = false;` | `a_live_mouse_report_is_forwarded_raw_when_the_session_has_mouse_mode_and_no_team_rows` |
| P6 | 198 | delete `&& !self.viewer.is_viewer()` (line 198 only; the same text is at 662 and 690) | `a_viewer_does_not_pass_mouse_reports_through_and_the_wheel_scrolls` |
| P7 | 209 | `report.map_or(read.len(), \|(start, _)\| start)` becomes `read.len()` | `a_segment_ends_at_a_later_mouse_report_and_scroll_mode_takes_one_byte_a_step` |
| P8 | 219 | delete the three lines `if start != offset { return None; }` | `a_segment_ends_at_a_later_mouse_report_and_scroll_mode_takes_one_byte_a_step` |
| P9 | 248 | in the Scroll arm `consumed: 1,` becomes `consumed: segment.len(),` | `a_segment_ends_at_a_later_mouse_report_and_scroll_mode_takes_one_byte_a_step` |
| P10 | 210 | `read == [0x1b]` becomes `true` | `in_the_picker_a_mouse_report_is_swallowed_and_only_a_lone_escape_cancels` |
| P11 | 619 | `if matches!(self.mode, Mode::Picker(_)) {` becomes `if false {` | `in_the_picker_a_mouse_report_is_swallowed_and_only_a_lone_escape_cancels` |

Which statement kills which mutant: P1 is killed only through the EMPTY read (under `>` it reaches the offset-0
`own_input` call, resets the timer, and the tick assertion fails); `step(b"abc", 3, ...)` passes under P1 in Live mode,
so the offset-at-the-end half of test 1 is not pinned against line 189, and `Picker` and `Scroll` mode, which index
`segment[..1]` and would panic on an empty segment, are never stepped at `offset == len` (a gap, recorded in
`docs/verification-debt.md` at acceptance, not closed here because the spec forbids new statements). P2 is killed by
the later-segment statement of test 2 (`step(b"ab", 1, ...)`), P3 by its focus-report statement.

A mutant that the old test does not fail is a finding about the old test (a pre-existing gap): record it and classify
(equivalent, unobservable, no seam, gap) per `AGENTS.md`; if the old test already did not pin it, the new test is not
required to. What the spec does not say: the tester also tries two mutants of its own on the lines of section 2 that
the table does not cover (for example `pass_through`'s `live &&` and `granted_top == 0` terms, and the Picker arm's
`consumed: 1`), classifies each survivor, and checks that each new test builds its own model and shares nothing but
`t0` and, for tests 1 to 3, `after`.

## 7. Memory and process safety

As spec 3j38 section 7: every cargo run through `target/scratch/3j35-guard/memguard.sh 2000 256 <log> -- env
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 timeout -k 10 900 cargo ...`, one at a time;
the developer runs the attach_model target, clippy and fmt only; the architect runs the full suite under the guard
before the push (the pre-push Sonar gate); scratch under `target/scratch/3j39-*`, deleted by its creator.

## 8. Pre-lock review record

Consultant review (report m_12274, 2026-12-10), all absorbed before the lock:

| # | Finding | Evidence | Resolution |
| --- | --- | --- | --- |
| 1 | Test 2's name covered only half of its statements: the later-segment statement kills P2, the focus statement P3 | read, `input.rs:93-106` | renamed `a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer`; test 1 aligned to "viewer idle timer" |
| 2 | P1 is killed only by the empty read, through the timer reset; `step(b"abc", 3)` passes under P1, and Picker or Scroll mode at `offset == len` (a panic on `segment[..1]`) is never stepped | read, `model.rs:189,195,239,246`, `prefix.rs:149-160` | stated in section 6; gap to be ledgered at acceptance |
| 3 | The line-multiset wording did not say that braces are compared with indentation | read | wording added to acceptance 2 |

The consultant read all eleven mutants against `model.rs`: the old test fails each and exactly one named new test fails
each (P5 and P8 leave unused-variable warnings, not errors; P9 at line 248, not 241). Nothing was executed; the
tester's pass is the probe.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Three findings (section 8): test 2's name covered half its statements, P1 is killed only through the empty read, brace-indentation wording | all absorbed before the lock | engineering |
| Tester pass | tester | Own mutant E1 (`pass_through` without `live &&`, `model.rs:202`) survives old and new tests: no test turns session mouse on and steps a mouse report outside Live mode | gap, ledger row; not a regression of this spec | engineering |
| Tester pass | tester | Own mutant E3 (Picker arm `consumed: 1` becomes `segment.len()`, `model.rs:241`) survives: every picker step in the old test is a one-byte segment | gap, ledger row | engineering |
| Tester pass | tester | P1's offset-at-the-end half is unpinned and `Picker` and `Scroll` mode panic on `segment[..1]` at `offset == len` (probe: `model.rs:239,246`); the suite kills P1 only through the idle-timer tick | gap named in section 6 before the lock, ledger row | engineering |
| Tester pass | tester | Plain `setsid timeout ... <bin>` forks and returns at once in this environment, so a run can be read before the binary finishes; the tester used `setsid -w` | process note, stored as memory 6ecde574 by the tester; the bound text stays as it is, no run was affected | engineering |
| Architect review | architect | CodeScene: `input.rs` 9.25 to 9.38, the 136-line Large Method is gone, but two Code Duplication findings are new (tests 1 and 2 repeat the expected idle-timeout tick vector) | recorded; the shared expected-value literal is a candidate for the assertion-literals spec | engineering; the file score is better, two findings introduced |

Tester pass: 36 old and 42 new tests passed, five repeat runs of the `input::` filter stable; line multiset delta exactly one removed `fn` line, seven added `fn` lines, six `#[test]`, six `}`, six `let t0`, two `let after`; P1-P11 killed in both layouts by the named new test (OLD layout by the giant test), with extra failing tests listed for P3, P4, P5, P7, P8, P9, P10 in other modules (all expected shared paths); every mutant build log showed a `Compiling a2amx` line; the restored source was touched and compared.

Architect fresh checks: `cargo test --test attach_model` 42 passed under the memory guard; `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean; `git diff --check` clean; no suppression added; sorted statement multiset of the old test and the seven new ones identical apart from the `fn` line and the extra `let t0` and `let after` lines; the diff touches only `tests/attach_model/input.rs`.

