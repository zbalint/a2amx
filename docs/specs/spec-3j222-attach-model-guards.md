# Spec 3j222: pin five guards of the attach model

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.
Scope: new tests in `tests/attach_model/mouse.rs` and `tests/attach_model/input.rs`. Does not touch
`src/`, existing tests, the fixtures in `tests/attach_model/main.rs`, `AGENTS.md` or `CHANGELOG.md`.
The architect removes the five matching rows of `docs/verification-debt.md` at acceptance.
Seam: the public `a2amx::attach::model::Model`.

## 1. Why

Five ledger rows (specs 3j38, 3j39, 3j40) name guards of `src/attach/model.rs` that are not pinned;
six tests close them (the pass-through guard gets two). Four of the guards can be broken with every
test passing. The end-of-read guard is already killed through an idle-timer read in live mode
(`tests/attach_model/input.rs:74-101`); its row is that picker and scroll mode are never tested. The model is pure, so no process, clock or daemon is
involved.

## 2. New tests in `tests/attach_model/mouse.rs`

Mouse reports are SGR: `\x1b[<button;column;row` then `M` (press) or `m` (release).

- `a_team_press_released_on_the_rule_row_does_nothing`: `team_model(t0)`; `assert_step` of
  `\x1b[<0;1;1M` gives no intents; `\x1b[<0;1;2m` gives no intents.
  (With the press on row 1 released on row 1, column 1 opens the picker.)
- `a_press_of_another_button_keeps_the_remembered_team_press`: `team_model(t0)`; `\x1b[<0;1;1M`,
  then `\x1b[<2;1;1M`, both no intents; `\x1b[<0;1;1m` gives `[Intent::OpenPicker]`.
- `a_mouse_report_in_the_picker_is_not_forwarded_to_the_session`: `ModelOptions::default()`; step
  `[0x02, b'w']` (`[Intent::OpenPicker]`), `picker_opened(vec![summary("s1"), summary("s2")])`,
  `on_output(b"\x1b[?1000h".to_vec(), t0)`; `assert_step` of `\x1b[<0;10;5M` gives no intents (so
  the whole report is consumed); `model.in_picker()` stays true.
- `a_mouse_report_in_scroll_mode_is_not_forwarded_to_the_session`: `ModelOptions::default()`; with
  session mouse off, step the wheel-up report `\x1b[<64;1;1M` (enters scroll mode), then
  `on_output(b"\x1b[?1000h".to_vec(), t0)`; `assert_step` of `\x1b[<0;10;5M` gives no intents.

## 3. New tests in `tests/attach_model/input.rs`

- `a_step_at_the_end_of_a_read_consumes_nothing_in_the_picker_and_in_scroll_mode`: one model in the
  picker and one in scroll mode, entered as in §2 (mouse output not needed). For each,
  `step(b"x", 1, t0)` equals `Step { consumed: 0, intents: vec![] }`.
- `the_picker_consumes_one_byte_of_a_longer_read`: a model in the picker;
  `model.step(b"jj", 0, t0).consumed` equals 1.

## 4. Claims about existing code

| claim | file:line | verified how |
| --- | --- | --- |
| `step` returns consumed 0 and no intents when `offset >= read.len()` | `src/attach/model.rs:189-194` | read |
| raw pass-through needs live mode, session mouse, no team rows and a non-viewer | `src/attach/model.rs:195-202` | read |
| a report parsed at `offset`, with no team rows or outside live mode, goes to `handle_mouse_button` and is consumed whole; button 0 does nothing there | `src/attach/model.rs:218-232, 618-627` | read |
| ordinary input (not a report at `offset`) is consumed one byte per step in `Picker` and `Scroll` | `src/attach/model.rs:237-250` | read |
| a claimed release with a remembered Team press acts only on row 1 (a Grid press can forward on row 2); only button 0 presses are remembered | `src/attach/model.rs:661-683` | read |
| `on_output` records the session's mouse mode in every mode | `src/attach/model.rs:261-265, 724-735, 794-807` | read |

## 5. Out of scope

Production code; other ledger rows; refactoring existing tests or fixtures.

## 6. Acceptance

1. The six tests pass on the current code (contract tests; there is no red phase).
2. `cargo test --test attach_model`, `cargo test`, `cargo clippy --all-targets -- -D warnings`,
   `cargo fmt --check`.
3. Scratch snapshot only, bounded as `AGENTS.md` says; all mutants isolated, in
   `src/attach/model.rs`, run with `cargo test --test attach_model`. Each fails the named test:
   - M1: drop `if claimed.row == 1` from the `Some(MousePress::Team)` release arm: rule-row test.
   - M2: `claimed_press` sets `self.mouse_press = None` when `claimed.button != 0`: other-button test.
   - M3: drop `live &&` from `pass_through`: both forwarding tests (the report is not parsed and one
  byte is consumed instead of the whole report).
   - M4: `offset >= read.len()` becomes `offset > read.len()`: end-of-read test (the existing idle-timer
  test fails too; the panic in the first case hides the second).
   - M5: in the `Picker` arm of `dispatch_mode`, `consumed: 1` becomes `consumed: segment.len()`:
     one-byte test.

## Amendment 1: two of the new tests are too weak

The tester's mutants survived: `claimed_press` also accepting button 2, and the `Picker` arm feeding
two bytes while reporting `consumed: 1`. Both changes are to tests this spec adds; nothing else moves.

- `a_press_of_another_button_keeps_the_remembered_team_press`: the button 2 press moves to row 2,
  `\x1b[<2;1;2M`. A wrongly accepted button would overwrite the Team press with a Rule press and the
  release on row 1 would give no intents.
- `the_picker_consumes_one_byte_of_a_longer_read`: two models put in the picker the same way, each
  with `summary("s1")`, `summary("s2")`, `summary("s3")`.
  `assert_eq!(model.step(b"jj", 0, t0), control.step(b"j", 0, t0))` and the existing
  `consumed == 1` assertion (on either result).

Acceptance: as §6, plus these mutants in `src/attach/model.rs` (isolated), each failing the named
test, and M2 and M5 still killed:

- T2: `if claimed.button == 0` becomes `if claimed.button == 0 || claimed.button == 2`.
- T5: in the `Picker` arm, `&segment[..1]` becomes `&segment[..segment.len().min(2)]`.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), single model slot, no advisor; tester
opencode-go/deepseek-v4.1-flash (OMP), advisor model not exposed. BLOCKED cycles: 0 (one
amendment, not from a BLOCKED). Tests only; engineering. CodeScene 98 to 98.
Developer's full run before the amendment and the tester's: 2404 passed, 0 failed, 3 ignored.
Mutants M1-M5, T2 and T5 killed; tester's T1, T3, T4 killed. Architect mutants (bounded, scratch
snapshot): T2, T5, pass-through guarded on the picker only, and the team release accepted up to row 2,
all killed. The tester did not run again after the amendment; its two changes are the ones its
surviving mutants asked for, and the developer and the architect each ran those mutants.
No survivors left. The five ledger rows this spec closes are removed.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft said all five guards survive every test, but the end-of-read guard is already killed by an idle-timer test; three claim rows were imprecise | corrected before lock |
| tester pass | tester | the other-button test pressed button 2 on the Team row, so counting button 2 as a press survived | Amendment 1 |
| tester pass | tester | the one-byte picker test checked only the count, so feeding two bytes survived | Amendment 1 |
