# Spec 3j40: `mouse_report_and_wheel_branches_are_exact` becomes five named tests

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j40-2026-12-10`. Location: main checkout, branch `develop`, from the commit
that holds this spec (after 3j39).

Scope (edit): `tests/attach_model/mouse.rs` only (delete one test, add five). Does not touch: `src/`, `Cargo.toml`,
`CHANGELOG.md`, `tests/attach_model/main.rs` and the other modules, any other test, `docs/` (the architect appends the
review record and any ledger rows at acceptance). No assertion or production behaviour changes: every statement keeps
its expected values; the only added statements are the repeated setup statements of section 3. Public seam unchanged:
`cargo test --test attach_model`.

## 1. Why

`mouse_report_and_wheel_branches_are_exact` (`tests/attach_model/mouse.rs:85-246`, 162 lines, 146 code lines as
CodeScene counts them, two Large Assertion Blocks) is one long sequence on a team model with session mouse on,
followed by a second wheel sequence on a model without session mouse. Its name says "exact" and nothing a failure could
use. Reading the press state (`mouse_press`) through the sequence shows that it is a list of independent rules whose
state is fresh at each boundary: every group starts with `mouse_press == None` and ends with it `None` again (the
wheel group uses its own model). So the groups can run on their own fresh model without changing a single expected
value, and a failure then names the rule that broke.

Unlike 3j38 and 3j39 the groups share setup: the three statements at lines 88-90 (`test_model(true, 2, ...)`,
`on_status`, `on_output`) build the state every group starts from, and the model without session mouse (line 188) is
used by two groups. Splitting therefore repeats the setup statements, and the spec says exactly which ones (section 3).
A helper for the three-line setup was considered and rejected: it would have five callers in this file, but it hides
the one fact each test depends on (a team model, two rows granted, mouse mode on) behind a name, and the later spec on
the assertion literals decides whether such a helper is the right shape.

Alternatives rejected: (a) leave it and list it as a false positive: a 146-line list of rules is the finding in
earnest; (b) one test per assertion: the press and release steps are a sequence, and a test per assertion would repeat
the setup and weaken what the sequence proves; (c) a table: the steps differ in report, model and expected result and a
table of closures hides the rule; (d) a setup helper (above); (e) merge the five tests back into fewer: the two
`no_mouse` groups share a model but pin different rules (the release guard and the wheel guards).

## 2. Claims about the existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The test is at `mouse.rs:85-246` (`#[test]` 85, `fn` 86, closing brace 246); the setup is lines 87-90 (`t0`, the model, `on_status`, `on_output`) | `mouse.rs` | read |
| The groups, in order: A 92-114 (claimed press on row 2, two releases on row 1); B 116-138 (button 0 press on row 1, wheel 64 on row 1, button 1 on row 2); C 140-155 (grid press on row 3 overwrites the Team press; claimed release on row 1 forwards); D 157-178 (Team press, grid release clears it, a release on row 1 does nothing); E 180-195 (grid release without a press: forwarded with session mouse, nothing without); F 196-245 (wheel sequence without session mouse) | `mouse.rs:92-245` | read |
| Each group starts with `mouse_press == None`: A (fresh model); B (A's last release took the press); D (C's release on row 1 took the Grid press at `model.rs:663`); E (D's last release took it); and ends the same way, except B, which ends with Team and C, which consumes it | `model.rs:663,675-681,692-704` | read (traced step by step; the consultant retraces) |
| B and C are one test: B's Team press is the state C's grid press overwrites, and C's release is what shows the overwrite (a surviving Team press would open the picker instead of forwarding) | `mouse.rs:118-155`; `model.rs:664,667` | read |
| E's second half (`no_mouse`, line 188) and F use the same model; E's step leaves its state unchanged (the grid release without session mouse takes `None`), so F can start from a fresh `no_mouse` | `mouse.rs:188-245`; `model.rs:692-697` | read |
| Columns 1 and 5 on row 1 are in the team line's picker region (the prefix and detail spans start at column 1), so a surviving Team press followed by a release on row 1 yields `OpenPicker` | `src/status/team_line.rs:168`; `tests/attach_model/switching.rs:87-94` (the same team model and a column 1 report open the picker) | read |
| Nothing else refers to the test by name | `rg -n mouse_report_and_wheel_branches_are_exact --glob '!target' .` finds `mouse.rs:86` and the specs 3j37, 3j38, 3j39 only | probed |
| Counts at `41bf76d` (before 3j39): mouse 12, input 4, target 36; 3j39 makes input 10 and the target 42; after this spec mouse 16 and the target 46 | `rg -c '^#\[test\]' tests/attach_model/*.rs` | probed (re-probed at the lock) |

## 3. The five tests

Cut each group's statements with a script, in their old order, assertions and comments unchanged. A new test is
`#[test]`, `fn <name>() {`, then the lines in the table, `}`. Setup statements repeated per test, as the old text has
them: `let t0 = Instant::now();` (line 87), `let mut model = test_model(true, 2, false, None, t0);` (88),
`let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);` (89), `let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);`
(90). The new tests go where the old test was, in the order below; `fmt` decides final whitespace.

| Old lines | New test | Setup lines | Statements |
| --- | --- | --- | --- |
| A 92-114 | `a_press_on_the_rule_row_makes_a_team_row_release_do_nothing` | 87, 88, 89, 90 | 92-114 |
| B+C 116-155 | `claimed_presses_of_other_buttons_do_nothing_and_a_grid_press_replaces_a_team_press` | 87, 88, 89, 90 | 116-155 |
| D 157-178 | `a_grid_release_discards_a_team_press_without_forwarding` | 87, 88, 89, 90 | 157-178 |
| E 180-195 | `a_grid_release_without_a_press_is_forwarded_only_with_session_mouse` | 87, 88, 89, 90 | 180-195 (including line 188's `no_mouse`) |
| F 196-245 | `without_session_mouse_the_wheel_scrolls_up_from_live_and_down_only_in_scroll_mode` | 87 and a repeat of line 188 (`let mut no_mouse = test_model(true, 2, false, None, t0);`) | 196-245 |

The repeated setup is the only added code. Total after: mouse 12 - 1 + 5 = 16; target 42 - 1 + 5 = 46 (3j39 is committed first).

## 4. Order of effects

Edit-only; no filesystem side effect beyond `tests/attach_model/mouse.rs`. Developer: write the new tests by cutting the
old statements with a script (no retyping), then delete the old test; leave everything unstaged. A rejected result
leaves only `target/scratch/3j40-dev/`, which the developer deletes.

## 5. Out of scope

Renaming other tests (the `survivor_*` tests), splitting the other large tests (switching and viewer_mode Large Methods),
a setup helper, merging duplicated assertions, the five-argument `test_model`, any production change. Trust boundaries:
none crossed (tests only).

## 6. Acceptance

All five tests pass on the current code (contract tests, no red phase).

1. `cargo test --test attach_model` passes: 46 passed (42 after 3j39, minus 1, plus 5). `--list` shows the five new
   names in `mouse::`, no `mouse_report_and_wheel_branches_are_exact`, and every other name unchanged. Judge: tester.
2. Statement identity: for the old test (`git show HEAD:tests/attach_model/mouse.rs`, lines 85-246, attribute to the
   closing brace) and the five new bodies, the multiset of non-blank lines differs only by: four extra copies of
   `let t0 = Instant::now();`, three extra copies of each of the lines 88, 89 and 90, one extra copy of line 188, and the
   five `#[test]`, `fn ...() {` and closing `}` lines of the new tests against the one of each of the removed test.
   Comment lines are identical. Exact text with indentation kept. Judge: tester lists the full diff; the architect reads
   it.
3. The rest of `mouse.rs` is byte-identical to `HEAD` except for the added tests and the removed one (`git diff --stat`
   shows only that file; `git diff -U0` hunks reviewed by the tester).
4. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
5. `cs check tests/attach_model/mouse.rs`: reported, not a gate. The Large Method of the old test is gone; record the
   assertion findings it leaves.
6. `git status --short` shows ` M tests/attach_model/mouse.rs` only (plus this spec if untracked). Judge: architect.
7. The mutation pass below.

Mutation pass (tester, scratch snapshot, old layout from `git archive` of the commit holding this spec, new from the
checkout, bounded as 3j39 section 6: `cargo test --no-run --test attach_model` under
`target/scratch/3j35-guard/memguard.sh 2000 256`, the binary run directly under `ulimit -v 3145728`, `ulimit -u` the
current thread count plus 300, `setsid timeout -k 5 120`, `--test-threads=2`, serial; after each mutant `touch` the
restored file and rebuild before the next baseline, and every mutant build log must show a `Compiling a2amx` line). Each
mutation is applied with `sed` addressed to the stated line of `src/attach/model.rs`, its `diff -u` shown and non-empty,
in both layouts. For each mutant the old layout must fail `mouse_report_and_wheel_branches_are_exact`, and the new
layout must fail the new test of the table; other tests may also fail (they are listed). None of the mutants loops
without consuming input or touches a path that re-executes the binary.

| Id | Line | Mutation | New test that must fail |
| --- | --- | --- | --- |
| R1 | 678 | `2 => MousePress::Rule,` becomes `2 => MousePress::Team,` | `a_press_on_the_rule_row_makes_a_team_row_release_do_nothing` |
| R2 | 702 | delete the line `self.mouse_press = Some(MousePress::Grid);` | `claimed_presses_of_other_buttons_do_nothing_and_a_grid_press_replaces_a_team_press` |
| R2b | 701 | `if report.button == 0 {` becomes `if report.button == 0 && self.mouse_press.is_none() {` (shows B and C must stay one test: B's Team press survives, and C's claimed release then opens the picker) | `claimed_presses_of_other_buttons_do_nothing_and_a_grid_press_replaces_a_team_press` |
| R3 | 692 | in `handle_grid_mouse`, `match self.mouse_press.take() {` becomes `match self.mouse_press {` | `a_grid_release_discards_a_team_press_without_forwarding` |
| R4 | 694 | `Some(MousePress::Grid) \| None if session_mouse => {` becomes `Some(MousePress::Grid) \| None => {` | `a_grid_release_without_a_press_is_forwarded_only_with_session_mouse` |
| R5 | 624 | `65 if matches!(self.mode, Mode::Scroll(_)) =>` becomes `65 =>` | `without_session_mouse_the_wheel_scrolls_up_from_live_and_down_only_in_scroll_mode` |
| R6 | 630 | `if !matches!(self.mode, Mode::Scroll(_)) {` becomes `if true {` | `without_session_mouse_the_wheel_scrolls_up_from_live_and_down_only_in_scroll_mode` |

A mutant that the old test does not fail is a finding about the old test (a pre-existing gap): record it and classify
(equivalent, unobservable, no seam, gap) per `AGENTS.md`; if the old test already did not pin it, the new test is not
required to. Two names claim less than they sound, and the consultant found why: B's "leave a Team press intact" and A's "clears the
press" cannot be observed, because a later step overwrites the state either way. M1 (`claimed_press` with an added `} else {
self.mouse_press = None; }` around lines 675-681) and M2 (`match self.mouse_press {` at line 663, no `take()`) survive the
old test and every new one; the names above say what is pinned. The tester confirms both, and the architect records each
survivor as a gap in `docs/verification-debt.md` at acceptance (not a security or delivery path). What the spec does not say: the tester also tries mutants of its own on the lines of section 2 that the
table does not cover (for example `claimed_press`'s `1 => MousePress::Team`, the `Some(MousePress::Grid) if
session_mouse` claimed-release arm at line 667, and `Some(MousePress::Team) => {}` at line 693, which the consultant
expects to be equivalent), classifies each survivor, and checks that each new test builds its own models and shares
nothing but its own `t0`.

## 7. Memory and process safety

As spec 3j38 section 7: every cargo run through `target/scratch/3j35-guard/memguard.sh 2000 256 <log> -- env
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 timeout -k 10 900 cargo ...`, one at a time;
the developer runs the attach_model target, clippy and fmt only; the architect runs the full suite under the guard
before the push (the pre-push Sonar gate); scratch under `target/scratch/3j40-*`, deleted by its creator.

## 8. Pre-lock review record

Consultant review (report m_12281, 2026-12-10), all absorbed before the lock:

| # | Finding | Evidence | Resolution |
| --- | --- | --- | --- |
| 1 | The B+C name claimed a Team press stays intact, which no assertion pins (C's grid press overwrites it either way); mutant M1 survives | read, `model.rs:675-681`, `mouse.rs:118-155` | renamed `claimed_presses_of_other_buttons_do_nothing_and_a_grid_press_replaces_a_team_press`; M1 to be confirmed by the tester and ledgered |
| 2 | The A name claimed the press is cleared, which no assertion pins; mutant M2 (`take()` removed at line 663) survives | read, `model.rs:663`, `mouse.rs:100-114` | renamed `a_press_on_the_rule_row_makes_a_team_row_release_do_nothing`; M2 to be confirmed and ledgered |
| 3 | R2 is killed by C alone; the mutant that needs B is `if report.button == 0 && self.mouse_press.is_none()` | read, `model.rs:701,667` | R2b added to the table |
| 4 | The picker-region evidence cited column 1 while the test uses column 5 | read, `status/team_line.rs:168` | evidence row cites `team_line.rs:168` |

The central claim held: the consultant traced every step; each group boundary leaves `mouse_press` `None`, mode Live,
`session_mouse` on, regions and status untouched; no blocker. R1-R6 compile, the old test fails each and exactly one new
test fails each. Nothing was executed; the tester's pass is the probe.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Four findings (section 8): two test names claimed more than they pin, R2 needs R2b, a wrong column in the evidence | all absorbed before the lock | engineering |
| Tester pass | tester | The spec expected survivor M2 (`take()` removed at `model.rs:663`) to be a gap. It is not: the existing test `a_team_click_release_clears_the_press_so_a_second_release_does_nothing` kills it in both layouts; the five new tests do not, so the old test did not pin it either | the spec's plan to ledger M2 was wrong; no ledger row; architect claim about existing coverage was unverified when locked (a claims-table miss: the grep for tests that pin line 663 was not run) | engineering |
| Tester pass | tester | M1 (`claimed_press` clearing the press on other buttons, `model.rs:681`) survives old and new tests | gap, ledger row | engineering |
| Tester pass | tester | Removal of the `Some(MousePress::Team) => {}` arm (`model.rs:693`) survives | equivalent (`take()` already consumed the press) | engineering |
| Tester pass | tester | Own mutants N3 (664), N7 (677) and N8 (667) survive the five new tests but are killed by existing mouse, switching and viewer tests | not debt; noted | engineering |
| Architect review | architect | CodeScene: `mouse.rs` score 6.56 to 6.11; the 146-line Large Method is gone but two Code Duplication findings are new (the repeated setup lines of tests 1-4) and Large Assertion Blocks stay | recorded; this split lowers the file score, the repeated setup was a stated decision (section 1), the assertion-literal spec and a shared setup decision come next | engineering; the score got worse, the readability of each test improved |

Tester pass: 42 old and 46 new tests passed (three repeats stable); acceptance 2 delta exactly +4 `let t0`, +3 each of old lines 88-90, +1 `no_mouse` line, +4 `#[test]`, +4 `}`, five `fn` lines for one; R1-R5 and R2b killed in both layouts by the named new test (OLD by the old test); R6 killed by the old test and, in the new layout, by test 5 plus two existing tests (listed collateral); every mutant build log showed `Compiling a2amx`; scratch deleted.

Architect fresh checks: `cargo test --test attach_model` 46 passed under the memory guard; `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean; `git diff --check` clean; no suppression added; the diff touches only `tests/attach_model/mouse.rs`, 32 insertions and 1 deletion, and its added and removed lines are exactly the setup lines, five `fn` lines and braces named above.

