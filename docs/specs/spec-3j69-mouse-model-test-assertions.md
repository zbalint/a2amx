# Spec 3j69: mouse model tests name the repeated step and output assertions

## 0. Status

LOCKED. Context id `a2amx-mouse-model-tests-3j69-2026-12-14`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `7e8a5bf`. Test-only (no `src/` change).

Scope (may be edited): `tests/attach_model/mouse.rs` only.
Does not touch: `src/`, `tests/attach_model/main.rs` and the other `tests/attach_model/*.rs` files, `tests/common/`, `docs/verification-debt.md` (unless the review finds a surviving helper mutant, which the architect records), CodeScene config.

## 1. Why

CodeScene findings at `7e8a5bf` (baseline `target/scratch/base-3j69`, 698 total) in `tests/attach_model/mouse.rs` (518 lines, 16 tests, all pure model tests with no daemon): Duplicated Assertion Blocks (line 1), Large Assertion Blocks at 4 (2 blocks), 28, 86, 118, 167, 198, 223, 280, 340, 386, 416, 439, 461, 483 (13 findings), Code Duplication at 86 and 167. Seventeen findings, one file.

Read in the file: 38 assertions of the shape `assert_eq!(model.step(<bytes>, 0, t0), Step { consumed: <n>, intents: vec![...] })`; in all 38 `consumed` equals the byte length of the input (9 for `\x1b[<0;..M` reports, 10 for `\x1b[<64..` and `<65..` reports, 2 for `[0x02, b'[']`; checked by script), 22 of them with `intents: vec![]`; 7 assertions that `model.on_output(bytes, t0)` equals `[Output(bytes), Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24))]`; and the wheel assertions that spell three identical `Intent::Scroll(..)` entries (lines 240-268, 355-359, 376-380). rustfmt expands each `Step { .. }` literal to 4-9 lines, which is what the assertion findings count.

Alternatives rejected: a table-driven loop over `(input, consumed, intents)` (hides which report each step pins, and the steps are stateful); moving the helpers to `tests/attach_model/main.rs` (the other files do not share this shape; this spec fixes one file); merging tests (each test keeps its name and its pin).

## 2. Target shape (all in `tests/attach_model/mouse.rs`)

1. `assert_step(model: &mut Model, input: &[u8], intents: Vec<Intent>, t0: Instant)`: asserts `model.step(input, 0, t0) == Step { consumed: input.len(), intents }`. It replaces every one of the 38 step assertions, so all of them read the same way: swallowed (22 sites, `vec![]`), forwarded (8 sites: the Forward-only lines 8, 18, 149, 157, 205, 330, 473, 490, each with its own forwarded bytes, shifted or not, written as `vec![Intent::Forward(b"..".to_vec())]`), wheel (5 sites, with `wheel_intents`), and the rest (the ESC at 324 and `[0x02, b'[']` at 346, each `vec![Intent::Redraw]`; `OpenPicker` at 400). One helper, no separate swallowed/forwarded variants (a variant that called `assert_step` would be a one-line pass-through; one that rebuilt the `Step` would duplicate it).
2. `wheel_intents(entering_scroll: bool, scroll: Scroll) -> Vec<Intent>`: three `Intent::Scroll(scroll)` entries written out explicitly (`Intent` derives only `Debug` and `PartialEq`, so `vec![x; 3]` does not compile; `Scroll` is `Copy`), with `Intent::Redraw` first when `entering_scroll` (the Redraw comes only from entering Scroll mode, `src/attach/model.rs` 613-616). Used at the five wheel sites (lines 236, 248, 259, 352, 371).
3. `status_output(bytes: &[u8]) -> Vec<Intent>`: the expected `on_output` result `[Output(bytes), Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24))]`. Used at the five two-element `on_output` assertions (lines 66, 286, 310, 444, 466). The three-element results (lines 76-82, 295-302) stay inline.
4. `consumed: input.len()` replaces the literal 9/10/2/1: it is the report's own length, not logic under test; all 38 old literals equal the input length (probed). The independent literal no longer double-checks the test's own input; the tester should not raise this.
5. Names of the 16 tests, their inputs and every other assertion are unchanged. Test count of `cargo test --test attach_model -- --list` stays 46 (16 in `mouse`). Rustfmt line counts of the new call sites are not claimed; the CodeScene scan decides what remains.

Order of side effects: none beyond what the tests already do (pure `Model` calls; no files, no daemon); a failing helper panics at the assertion with the same left/right diff as before, naming the helper's line (failure text differs only in the panic location).

## 3. Out of scope

`src/attach/model.rs`, `tests/attach_model/main.rs`, the other six files of the target; changing any input byte, row, column or test name; splitting or merging tests; the line-1 Duplicated Assertion Blocks if it persists (reported, not contorted).

## 4. Acceptance

Developer, re-run by the architect: `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `git diff --check`; `cargo test --test attach_model` (46 pass); full `cargo test` (rerun once for the known flake `attach_session::client_file_prefix_reaches_attached_session`). `git status --short` shows only `tests/attach_model/mouse.rs`. `cargo test --test attach_model -- --list` unchanged from `7e8a5bf` (46, same names).

CodeScene (architect): `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out target/scratch/3j69-cand --index` after `git add`, then `compare target/scratch/base-3j69 target/scratch/3j69-cand`: no finding added anywhere; the Large Assertion Blocks and the two Code Duplication findings in `mouse.rs` cleared or each remaining one named and judged; Duplicated Assertion Blocks reported either way.

Mutation (tester, scratch snapshot, in-process tests, no daemon; the in-process model has no re-executing path, all mutants isolated): production behaviors the 16 tests pin, each mutant naming its killing test: forwarded report not shifted by `granted_top` (killed by `step_session_mouse_pass_through_and_row_shifting`); shift using the desired instead of the granted top (`survivor_shift_uses_granted_top_not_desired_top`); a non-zero-button claimed press stored; a grid release forwarded without `session_mouse` or with it for a viewer; a claimed team press not cleared after release; wheel in Live without `session_mouse` entering Scroll; wheel down in Live scrolling; mouse mode 1001/1006/25 or a truncated `ESC[?1000` toggling capture; a toggle without the `ESC[?` prefix recognized; a toggle at an odd offset missed; picker mode on_output emitting intents. Also: a production mutant that consumes fewer bytes than the report (killed at every site only if `assert_step` compares `consumed`); a production mutant dropping the Redraw from `enter_scroll_mode` (killed by the `wheel_intents(true, ..)` sites at 236 and 371); a Redraw placed last instead of first (killed by order). Helper mutants classified: `assert_step` ignoring `consumed` or ignoring `intents`, `status_output` dropping the status line or a byte, `wheel_intents` returning two scrolls, ignoring `entering_scroll`, or putting Redraw last. A helper mutant surviving because no test shows a consumed mismatch is classified as test-code, not a gap.

## 5. Claims table

| Claim | Where | Verified |
| --- | --- | --- |
| 38 `step` assertions in `mouse.rs`, `consumed` equals the input length in all 38 | `tests/attach_model/mouse.rs`; script over the file | probed |
| 22 assertions have `intents: vec![]` | `grep -c "intents: vec!\[\]"` | probed |
| `Step { consumed: usize, intents: Vec<Intent> }`; `Intent` derives `Debug, PartialEq` only (not `Clone`), `Scroll` is `Copy` | `src/attach/model.rs` 100-108; `src/emulator.rs` 94-95 | read |
| 7 occurrences of `render_status(&StatusBar::new("s1", None, 0x02), 80, 24)` in the file | `grep -n` | probed |
| the target has 46 tests, 16 in `mouse` | `cargo test --test attach_model -- --list` | probed |
| `test_model`, `team_status`, `summary`, `visible_viewport` live in `main.rs`; the new helpers are local to `mouse.rs` | `tests/attach_model/main.rs` 14-44 | read |

Unverified before lock: the post-change assertion-block count; the scan decides. The consultant reviewed the draft (F1-F5 applied: one `assert_step`, explicit scroll entries, `entering_scroll`, consumed note, stated mutants).

## Amendment 1: mode 1004 pin (pre-existing gap found by the tester pass)

Found by the tester's independent mutant O3 (REPORT m_13269): `mouse_mode_toggle` (`src/attach/model.rs:807`) accepting mode 1004 (`matches!(mode, 1000 | 1002 | 1003 | 1004)`) survives the whole `attach_model` target. Mode 1004 is focus reporting (`src/emulator/encode.rs:225`; the restore sequence in `src/terminal.rs:12` resets it), so the mutant changes the observable `session_mouse` state. No test sends `ESC[?1004h` or `ESC[?1004l` to a model; the old file had none either (the three near-miss modes the old test pinned were 1001, 1006 and 25). It is a gap on the attach input path, closed in this candidate (owner direction: no follow-up spec for a gap a mutation pass finds).

Change, `tests/attach_model/mouse.rs` only: one new test, `focus_reporting_toggle_is_not_a_mouse_mode`, placed after `a_mouse_mode_toggle_at_an_odd_offset_is_recognized`. It uses the helpers of §2 and these steps, each from a fresh `test_model(false, 0, false, None, t0)`:

1. `on_output(b"\x1b[?1004h")` equals `status_output(b"\x1b[?1004h")`, then `assert_step(.., b"\x1b[<0;5;3M", vec![], t0)` (the report is swallowed: `session_mouse` is still false). A model that accepts 1004 as a mouse mode forwards it.
2. A second model: `on_output(b"\x1b[?1000h")` (enable), then `on_output(b"\x1b[?1004l")` equals `status_output(b"\x1b[?1004l")` (no `MOUSE_CAPTURE` re-emit), then `assert_step(.., b"\x1b[<0;5;3M", vec![Intent::Forward(b"\x1b[<0;5;3M".to_vec())], t0)` (mouse reporting is still on). A model that accepts 1004 as a mouse mode treats the `l` as a disable, re-emits capture and swallows the report.

The test is new and named for its behavior; `scan_session_mouse_modes_and_picker_update` is not extended (it is already the longest test in the file).

Counts that this amendment changes: `cargo test --test attach_model -- --list` is 47 tests, 17 in `mouse` (the 16 old names unchanged plus the new one). Everything else in §2 to §5 stands. Mutation plan addition (tester): mode 1004 accepted as a mouse mode (killed by the new test, both steps; state which step kills which of two sub-mutants: 1004 accepted for `h` only, for `l` only, with the new test required to kill each), and the 16-test regression run on the amended file.

Order of side effects: none (pure model calls). Post-implementation checks: fmt, clippy, `git diff --check`, `cargo test --test attach_model` (47), full `cargo test`, CodeScene scan with no finding added.

## Amendment 2: the neighbors of the three mouse modes are pinned as a class

Found by the tester's re-pass (REPORT m_13287, its own mutants M17 and M18): `matches!(mode, 1000 | 1002 | 1003)` at `src/attach/model.rs:807` widened to also accept 1005, or to also accept 999, survives the whole `attach_model` target. Amendment 1 pinned only 1004; the old file pinned only 1001, 1006 and 25 (all `l` forms). The accepted set is `{1000, 1002, 1003}`; a widening by one neighbor is the realistic mutation, so the near-miss class is pinned in one named test instead of one more value per round (this is the last amendment of the class; the loop guard stops a third).

Change, `tests/attach_model/mouse.rs` only: `focus_reporting_toggle_is_not_a_mouse_mode` (Amendment 1) is replaced by `modes_next_to_the_mouse_modes_are_not_mouse_modes`, same place in the file, for each `mode` in `[999, 1001, 1004, 1005, 1006]` (a `for` loop over `b"..."`-free decimal modes; the escape bytes are built with `format!("\x1b[?{mode}h")` and `format!("\x1b[?{mode}l")` as `Vec<u8>`), with the two steps of Amendment 1 unchanged and each from a fresh `test_model(false, 0, false, None, t0)`:

1. `on_output(ESC[?<mode>h)` equals `status_output(ESC[?<mode>h)`, then `assert_step(.., b"\x1b[<0;5;3M", vec![], t0)` (swallowed).
2. A second fresh model: `on_output(b"\x1b[?1000h")`, then `on_output(ESC[?<mode>l)` equals `status_output(ESC[?<mode>l)` (no `MOUSE_CAPTURE` re-emit), then `assert_step(.., b"\x1b[<0;5;3M", vec![Intent::Forward(b"\x1b[<0;5;3M".to_vec())], t0)`.

`scan_session_mouse_modes_and_picker_update` is not touched (its 1001, 1006 and 25 cases stay; the new test repeats 1001 and 1006 on purpose so the loop is the one place that states the neighbor set). Test count stays 47, 17 in `mouse`.

Ceiling, recorded in `docs/verification-debt.md` by the architect at commit: a mutation that accepts a far mode (any value outside `[999, 1001, 1004, 1005, 1006]` and `{1000, 1002, 1003}`, e.g. 2004) is not pinned. No test can enumerate every mode; the neighbors are the realistic off-by-one and adjacent-block mutations. Class: no seam (an exhaustive pin needs a mode-set seam in `mouse_mode_toggle`, which a test-only spec does not add).

Mutation plan (tester, final round for this class, narrow, scratch only, same bounds): the 15 mutants "accept mode M for h only, for l only, for both" with M in `[999, 1001, 1004, 1005, 1006]`, each killed by the new test (name the step); plus the unmutated `attach_model` target run (47 pass) and a 3x flake run of the new test. No further mode-set mutants beyond this list.

Order of side effects: none (pure model calls). Post-implementation checks: fmt, clippy, `git diff --check`, `cargo test --test attach_model` (47), full `cargo test`, CodeScene scan with no finding added.

## Amendment 3: mode 25 is pinned for `h` as well

Found by the tester's Amendment 2 re-pass (REPORT m_13302): adding 25 to the accepted `h` toggles in `mouse_mode_toggle` (`src/attach/model.rs`) survives the whole `attach_model` target (47 pass). The claim in Amendment 2 that the old scan test already pins 25 was true only for `ESC[?25l` (`tests/attach_model/mouse.rs`, the ignored-mode loop of `scan_session_mouse_modes_and_picker_update`); `ESC[?25h` (show cursor, which every full-screen program sends) was never pinned, on the old code or after Amendment 2. That claim was recalled, not probed: an architect miss recorded in the review record.

Change, `tests/attach_model/mouse.rs` only: the list in `modes_next_to_the_mouse_modes_are_not_mouse_modes` becomes `[25, 999, 1001, 1004, 1005, 1006]`. Nothing else changes; the test count stays 47, 17 in `mouse`. The existing 25 case in the scan test stays.

The set stays a class of known neighbors plus the one terminal mode real programs send (25); a mode outside the list is still the recorded ceiling of Amendment 2. This is the last amendment of the class: the tester's re-pass covered every list mode for `h`, `l` and both, and 25 was the only survivor.

Mutation plan (tester, narrow, scratch only, same bounds, one mutant at a time): accept 25 for `h` only, `l` only, both, each killed by the amended test (name the step); the unmutated `attach_model` run (47 pass) and a 3x repeat of the amended test. Carried forward unchanged from REPORT m_13302: the other 15 mode mutants, M17-M19, M1-M7, M11-M16 (the loop body is unchanged; only the list grows by one value that the loop treats like the others).

Developer checks after the edit: fmt, clippy, `git diff --check`, `cargo test --test attach_model` (47), full `cargo test`, CodeScene scan with no finding added.

## Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5 (draft review only; amendments had no consultant review); developer Gemini 4 Hydrogen (Medium); tester gpt-5.6-luna.

BLOCKED/amend cycles: 1 BLOCKED (the tester's process bound, resolved by adjudication, no spec change) and 3 amendments (Amendment 1: mode 1004; Amendment 2: the neighbors of the mouse modes as a class; Amendment 3: mode 25 for `h`).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | Sections 2 items 2 and 5 contradicted each other: shifted forwards were listed and excluded | One rule stated once |
| Draft review | consultant | `vec![x; 3]` for the wheel intents does not compile: `Intent` is not `Clone` | The builder constructs each intent |
| Draft review | consultant | Inline wheel literals would have left the Large Assertion Block finding of the old test at line 223 | One `assert_step` for all 38 sites |
| Draft review | consultant | The flag of the wheel-intents builder was unnamed | Named `entering_scroll` |
| Draft review | architect | The draft's rustfmt line estimates were wrong | The scan decides; estimates dropped |
| Tester pass 1 | tester | Mutant O3 (mode 1004 accepted) survived: the architect's mutation plan listed only 1001, 1006 and 25, and the consultant did not ask what the spec does not say | Amendment 1 |
| Tester pass 2 | tester | Mutants M17 (1005 accepted) and M18 (999 accepted) survived: a per-value fix left the neighbors of the class open | Amendment 2 pins the class in one named test |
| Tester pass 3 | tester | Mode 25 accepted for `h` only survived: Amendment 2 claimed the old scan test pins mode 25, but it pins `ESC[?25l` only; the claim was recalled, not probed (architect miss; amendments had no consultant review) | Amendment 3 adds 25 to the list |
| Tester pass | tester | The first matrix script, started from the checkout root, mutated `src/attach/model.rs` in the shared checkout; the tester restored it and the architect confirmed `git diff -- src` empty and the status clean | The tester derives the scratch root from the script directory; mutants only in the snapshot |
| Tester pass | tester | After its last mutant the tester showed working for 30+ minutes with no process, until the architect asked for a status | Majel's process guidance: report when the last run ends; one check-in; build, test and wait times reported separately |

Surviving mutants: none from the tester after Amendment 3. The helper mutants that only weaken an assertion in `assert_step` or `status_output` are test-code and survive by nature (review record only). One ceiling is recorded in `docs/verification-debt.md`: a far mode outside the pinned set (for example 2004) is not pinned; class no seam.

Final checks (architect, final tree): fmt, clippy and `git diff --check` clean; full `cargo test` rc 0 (75 suites, 2086 passed, 0 failed, 3 ignored, no flake); `--list` 47 in `attach_model` (17 in `mouse`), the same names as before except the focus-reporting test, which Amendment 2 replaced with `modes_next_to_the_mouse_modes_are_not_mouse_modes`; CodeScene 698 to 681 (tests 646 to 629), none added; `mouse.rs` Code Duplication 2 to 0, Duplicated Assertion Blocks 1 to 0, Large Assertion Blocks 14 to 0.

Change tags: `engineering` for `assert_step`, `wheel_intents`, `status_output` and the mode-class test (each removes a repeated pin the file states 38 times or pins one behavior); no `cs-driven` change.
