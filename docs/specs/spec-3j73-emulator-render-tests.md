# Spec 3j73: emulator render tests split by what they pin, the two Large Methods become named tests, repeated assert shapes get names

## 0. Status

LOCKED. Context id `a2amx-emulator-render-tests-3j73-2026-12-15`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `4e93fe6`. Test-only (no `src/` change).

Scope (may be edited): `tests/emulator_render.rs` (deleted, its content moves) and the new `tests/emulator_render/main.rs`, `tests/emulator_render/full_render.rs`, `tests/emulator_render/update.rs`, `tests/emulator_render/mirror.rs`, `tests/emulator_render/scroll.rs`.
Does not touch: `src/`, `tests/emulator_roundtrip.rs`, `tests/common/`, `docs/` (the architect updates `docs/cs-false-positive-candidates.md` and `docs/verification-debt.md` at acceptance), `Cargo.toml` (a `tests/<name>/main.rs` target is found by Cargo like `tests/picker/main.rs`), CodeScene config.

## 1. Why

CodeScene findings at `4e93fe6` (baseline `target/scratch/base-3j72`, 661 total) in `tests/emulator_render.rs` (657 lines, 26 tests): Low Cohesion (line 1), Large Method at `render_line_and_styles_emit_exact_literal_bytes` (429, 90 lines) and `mode_transitions_and_damage_updates_emit_exact_literal_bytes` (524, 101 lines), Code Duplication at lines 101, 115 and 129, and Large Assertion Blocks at 30, 52, 63, 271, 366, 404, 429, 524 and 630.

Read in the file:
- The two Large Methods each hold several unrelated behaviors behind one name. The first checks a wide-glyph row, a row ending in a wide glyph, a style change inside a row and twelve SGR attribute or color sequences. The second checks eight single-mode updates, the keypad toggle, the mouse mode sequence with a full render, and five damage updates (write and step back, erase, a combining mark, a combining mark on a wide glyph, a cursor move). A failure says only which of the two big names failed.
- The three tests at 101, 115 and 129 are the same shape: feed text, `render_full`, assert the bytes contain one escape string with the same lossy-string message.
- Six asserts in five tests check `render.starts_with(<a long literal>)`: at 34, 57 and 68 with a `render: {render:?}` message (the fn lines are 30, 52 and 63), and at 459, 633 and 639 without one (459 sits inside the Large Method). The SGR table's own `starts_with` at 517 keeps its `seq` message and does not use the helper.
- The 26 tests pin four different things: the bytes `render_full` emits, the bytes `render_update` emits, that a mirror fed the renders equals the source, and the scrolled viewport. Six tests mix the byte helper `contains_escape` with `assert_same_screen` (271, 299, 331, 366, 414 and 74), so the helpers do not divide the file; the public call and the property each test pins do. Those are the four groups the Low Cohesion finding points at, and the split follows them.

Prior lesson in this area: specs 3j70 (picker) and 3j71 (status) split oversized test files along what the tests pin and kept every test name; the architect's classification in `docs/cs-false-positive-candidates.md` row 4 covers the Large Assertion Blocks of this file (a literal expectation is the test) but not its Large Methods or Low Cohesion. This spec leaves the Large Assertion Blocks at 271 (a `Modes` literal), 366 and 404 (five reply asserts, one per query) as they are; they are the literal expectations that row names.

Alternatives rejected: a single file with only the two splits (Low Cohesion stays; the four groups of what the tests pin are real, and the picker and status specs set the precedent); table-driving the five damage updates (each has its own setup and expected bytes, a table would hide what each pins); moving `unsupported_query_and_title_side_effects_are_ignored` into `tests/emulator_roundtrip.rs` next to `feed_answers_terminal_queries_from_one_place` (that file is out of scope; the test is parked in `update.rs` to keep the scope, and `update.rs`'s module doc names only render_update bytes, so the test is the one admitted misfit); changing `emulator_roundtrip.rs` (its six findings are the same row-4 shape, one assertion per screen cell); a `Screen` or `render` assertion type (it would only relocate the literals).

## 2. Target shape

### 2.1 `tests/emulator_render/main.rs`

Created from `tests/emulator_render.rs` (git sees a delete and five new files). It keeps the file's `//!` line, declares `mod full_render; mod mirror; mod scroll; mod update;` and holds what more than one module uses (`SIZE`, `assert_same_screen`, `contains_escape`, `assert_render_starts_with`), as private items the modules reach through `super::`:
- `const SIZE`, `fn assert_same_screen` and `fn contains_escape`, moved unchanged;
- `fn assert_contains_escape(bytes: &[u8], escape: &[u8])` (lives in `full_render.rs`, its only three callers; not in `main.rs`): `assert!(contains_escape(bytes, escape), "rendered bytes: {:?}", String::from_utf8_lossy(bytes))`. It replaces the assertion block at 107 to 111, 121 to 125 and 135 to 142 (the three duplicated tests);
- `fn assert_render_starts_with(render: &[u8], expected: &[u8])` (in `main.rs`, used by `full_render.rs` and `update.rs`): `assert!(render.starts_with(expected), "rendered bytes: {:?}", String::from_utf8_lossy(render))`. It replaces the six `starts_with` asserts named in section 1 (the three without a message gain one).

`row_text` moves to `scroll.rs` (its only user, `page_up_reveals_literal_history_and_bottom_restores_live_rows`). No other helper is added. `use` lines are whatever each file needs (`-D warnings`).

### 2.2 `tests/emulator_render/full_render.rs` (the bytes `render_full` emits), 10 tests

Moved verbatim (with the section 2.1 helper substituted where it applies): `default_origin_full_render_preserves_original_bytes`, `shifted_origin_full_render_positions_every_row`, `full_render_never_switches_the_client_alternate_screen`, `full_render_preserves_the_last_column_without_erasing_it`, `full_render_keeps_clearing_after_a_short_row`, `full_render_preserves_the_last_column_after_a_wide_glyph`, `style_back_to_default_emits_only_the_reset_and_a_background_space_is_kept`.

Three new tests from the first three blocks of `render_line_and_styles_emit_exact_literal_bytes` (each keeps its emulator size, input and expected bytes unchanged):
- `full_render_of_a_wide_glyph_row_emits_exact_bytes`: the 4 by 2 `漢x` block (lines 430 to 442);
- `full_render_of_a_row_ending_in_a_wide_glyph_omits_the_clear_to_end_of_line`: the 4 by 1 `ab漢` block (444 to 455);
- `full_render_resets_before_a_style_change_inside_a_row`: the 4 by 1 `a\x1b[1mb` block (457 to 461), asserted with `assert_render_starts_with`.

### 2.3 `tests/emulator_render/update.rs` (the bytes `render_update` emits, and the replies `feed` returns), 15 tests

Moved verbatim (helper substituted where it applies): `default_origin_incremental_render_literal`, `first_update_preserves_shifted_origin`, `shifted_origin_incremental_render_and_snapshot`, `snapshot_does_not_consume_damage`, `combining_mark_on_the_cell_under_a_stationary_cursor_is_rendered`, `unsupported_query_and_title_side_effects_are_ignored`.

Nine new tests from the two Large Methods. Every expected literal below is the existing one; each new test builds its own state from `Emulator::new`, so no test relies on a previous test's emulator (the throwaway probe at the base, section 6, ran each setup with the same literals and passed):
- `each_sgr_attribute_and_color_update_emits_its_literal_sequence`: the twelve-row table of lines 463 to 520 as `(seq, sgr)` pairs (`seq: &[u8]`, `sgr: &str`; the assertion uses `format!(..).as_bytes()`); for each row a fresh 4 by 1 emulator, `render_full`, `feed(seq)`, and `render_update()` must start with `format!("\x1b[1;1H\x1b[0m\x1b[0m{sgr}A\x1b[0m\x1b[K")` (`seq` still ends in `A`; `sgr` is the row's old expected SGR, for example `\x1b[38;5;1;48;5;2m` for `\x1b[31;42mA`), with the `seq {seq:?}` message.
- `each_mode_change_alone_updates_with_the_cursor_home_and_that_one_sequence`: the eight-row table of lines 525 to 561, unchanged.
- `application_keypad_mode_toggles_on_and_off_with_its_own_sequence`: a fresh 4 by 2 emulator after `render_full`; `\x1b=` then `\x1b>` with the two asserted updates of lines 564 to 567.
- `mouse_mode_changes_switch_off_the_previous_mode_and_a_full_render_restates_the_current_one`: a fresh 4 by 2 emulator after `render_full`; the feeds and asserted updates of lines 569 to 593, the `render_full` literal at 576 to 586 and the closing `assert_eq!(emu.render_update(), b"")` at 595.
- `writing_a_cell_and_stepping_back_updates_the_row_and_the_cursor`: a fresh 4 by 2 emulator after `render_full`; `A\x1b[D` and the literal of lines 597 to 600.
- `erasing_the_cell_under_the_cursor_updates_a_blank_row`: the same setup, update consumed, then `\x1b[1X` and the literal of lines 602 to 605.
- `a_combining_mark_updates_its_base_cell_and_puts_the_cursor_after_it`: a fresh 4 by 2 emulator after `render_full`; feed `A`, `render_full`, feed `\u{301}`, the literal of lines 609 to 612.
- `a_combining_mark_on_a_wide_glyph_puts_the_cursor_after_the_glyph`: lines 613 to 620, unchanged.
- `moving_the_cursor_re_renders_the_row_it_left_and_the_row_it_enters`: the setup of `a_combining_mark_updates_its_base_cell_and_puts_the_cursor_after_it` (4 by 2, `A`, `render_full`, `\u{301}`), its update consumed, then `\x1b[2;3H` and the literal of lines 622 to 626.

### 2.4 `tests/emulator_render/mirror.rs` (a mirror fed the renders equals the source), 8 tests

Moved verbatim: `incremental_render_mirrors_content_cursor_modes_and_buffer_switches`, `resize_requires_a_new_size_full_render`, `cursor_and_mode_only_transitions_are_rendered_without_screen_damage`, `mouse_mode_transitions_cover_click_motion_and_off`, `exact_cursor_cell_damage_survives_incremental_rendering`, `render_preserves_wide_and_combining_cells_and_drops_side_effects`, `every_underline_variant_maps_to_the_public_underline_bit`, `combining_updates_include_wide_bases_and_the_right_margin`.

### 2.5 `tests/emulator_render/scroll.rs` (the scrolled viewport), 3 tests

Moved verbatim, with `row_text` beside them: `no_change_and_scrolled_viewport_pause_incremental_updates`, `page_up_reveals_literal_history_and_bottom_restores_live_rows`, `scroll_variants_obey_history_and_live_boundaries`.

### 2.6 Test names and count

Before: 26 tests. After: 36 (26 minus the two Large Methods plus 12 new: 3 in section 2.2, 9 in 2.3). `cargo test --test emulator_render -- --list` after the change, with the module prefix (`full_render::`, `update::`, `mirror::`, `scroll::`) stripped and sorted, equals the base list (saved before editing) minus `render_line_and_styles_emit_exact_literal_bytes` and `mode_transitions_and_damage_updates_emit_exact_literal_bytes`, plus the twelve names above and no other change.

## 3. Out of scope

`src/`, `tests/emulator_roundtrip.rs`, the Large Assertion Blocks at the base lines 271, 366 and 404 (`docs/cs-false-positive-candidates.md` row 4), any test behavior change beyond the splits and the three added assertion messages, any new production seam, CodeScene configuration, `docs/`.

## 4. Acceptance

Run from the checkout on `develop` after the change (`CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2`; the suite passes in a hosted session with its ambient environment, per AGENTS.md):
1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `git diff --check` pass with no output (the judge: their exit codes).
2. `cargo test --test emulator_render` passes (36 tests) and the `--list` comparison of section 2.6 is exact (the developer saves the base list before editing, as `target/scratch/3j73-base.list`).
3. `cargo test` (all suites) passes; the developer states the counting method (the sum of the `passed` fields of the `test result` lines).
4. `git status --short` lists only `D tests/emulator_render.rs` and the five new files (the architect, at review).
5. `rg -n "emulator_render" tests scripts .github .semgrep Cargo.toml` finds no path that names the old single file (probed at the base: no hit outside `docs/`; run after the change by the architect).
6. The architect's `scripts/codescene-count.sh scan --index` and `compare` against `target/scratch/base-3j72` report no new rule and function pair other than a finding that moved with its test (the compare lists a moved finding as added; the architect reads each by rule and function). The spec does not predict which findings clear; Large Assertion Blocks is relative to the whole file, and the architect lists afterwards which stayed.
7. Every test here is a contract test over unchanged `src/`: it passes on the base, so there is no red phase. The twelve new tests are shown live by the mutants of section 5.

## 5. Mutation check (tester, scratch snapshot, bounded as in AGENTS.md)

The developer names, for each behavior below, the repo test that fails on a mutant; the tester reruns them. Mutants edit production code in a scratch snapshot only (isolated: none re-executes the binary):
- `src/emulator/encode.rs` `append_keypad_mode` (182, 184): swap `\x1b=` and `\x1b>`. Expected: the keypad test, the mode table, `mirror::cursor_and_mode_only_transitions_are_rendered_without_screen_damage`.
- `append_mouse_mode` (196 to 198): remove the "previous mode off" branch. Expected: the mouse test of 2.3.
- `append_mouse_mode` (195): drop the 1003 reset of a full render. Expected: the same test (its `render_full` literal).
- `append_cell_glyph` (71 to 75): drop the zero-width loop. Expected: the three combining tests of 2.3 and `mirror::render_preserves_wide_and_combining_cells_and_drops_side_effects`.
- `src/emulator.rs` `render_line` (545 to 547): emit `\x1b[K` also when `output_col == cols`. Expected: the row-ending-in-a-wide-glyph test and `full_render_preserves_the_last_column_without_erasing_it`.
- `append_cell_style` (100): drop the `\x1b[0m`. Expected: the SGR table, `full_render_resets_before_a_style_change_inside_a_row`.
- `STYLE_SGR_PARAMS` (85): the strikeout parameter 9 to 10. Expected: the SGR table.
- `append_cursor` (163, 165): swap `?25h` and `?25l`. Expected: the write-and-step-back test and the cursor move test.
- `is_synthetic_cursor_damage` (`src/emulator.rs:562-575`, called from `collect_damage`): drop the `!cursor_changed &&` conjunct, so the row the cursor enters is filtered as synthetic. Expected: `moving_the_cursor_re_renders_the_row_it_left_and_the_row_it_enters`.
- `render_line_cells` (`src/emulator.rs:512`): in the skipped-cell branch `output_col = col.saturating_add(1)` to `output_col = col`, which adds a stray cursor-position escape after a wide glyph. Expected: `full_render_of_a_wide_glyph_row_emits_exact_bytes` (inferred by the consultant, the tester confirms).
- `is_synthetic_cursor_damage`: force `raw_cell_unchanged` to true (as if the cell never changed). Expected: the write-and-step-back and erase tests (the cursor cell's own damage must not be dropped; the tester confirms).
- Liveness rule: each of the twelve new tests must fail on a mutant of its own named behavior, not only on a mutant that breaks every full literal (the keypad or `?25h` swaps do); the developer names the pair, the tester confirms; a new test no mutant can fail is named (equivalent, unobservable, no seam or gap).
A survivor in committed code becomes a row of `docs/verification-debt.md` or a hardening spec, per AGENTS.md.

## 6. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `tests/emulator_render.rs` has 26 tests and 657 lines | `cargo test --test emulator_render -- --list`, `wc -l` | probed at `4e93fe6` |
| The two Large Methods are lines 429 to 521 and 524 to 627 and each holds the blocks section 2 names | `tests/emulator_render.rs` | read |
| The three duplicated tests are lines 101 to 143 | `tests/emulator_render.rs` | read |
| `assert!(contains_escape(..))` appears at 278, 279, 280, 323, 351, 372, 422 (no message) and the lossy-string message is only at 107, 121 and 135 | `tests/emulator_render.rs` | probed (`rg -n contains_escape`) |
| `row_text` has two uses, both in `page_up_reveals_literal_history_and_bottom_restores_live_rows` (221, 235) | `tests/emulator_render.rs` | read |
| Each new update test's setup produces the old literal: write and step back, erase, combining mark and cursor move, keypad toggle, the mouse sequence with the `render_full` literal | five throwaway tests with the section 2.3 setups and literals, in an untracked `tests/zz_probe_3j73.rs` (deleted) | probed at `4e93fe6`: 5 passed |
| A `tests/<name>/main.rs` with `mod` files is a Cargo test target without `Cargo.toml` changes | `tests/picker/main.rs`, `tests/slack/main.rs` | read |
| No path outside `docs/` names `tests/emulator_render.rs` | `tests scripts .github .semgrep Cargo.toml` | probed (`rg emulator_render`: only `docs/cs-false-positive-candidates.md` and specs) |
| Cursor-move damage comes from alacritty's `term.damage()` bounds, filtered by `is_synthetic_cursor_damage`; the old literal (622 to 626) pins the two rendered rows | `src/emulator.rs:446-464, 562-575`, `tests/emulator_render.rs:621-626` | read |
| `append_keypad_mode`, `append_mouse_mode`, `append_cell_glyph`, `append_cell_style`, `append_cursor`, `STYLE_SGR_PARAMS` are at the lines section 5 names | `src/emulator/encode.rs` | read |
| `render_line` emits the closing `\x1b[K` only when `output_col < cols` | `src/emulator.rs:543-547` | read |

## 7. Order of operations

A test-only refactor: no validation, authorization or external side effect beyond the emulator each test already creates; a failing edit leaves the tree unstaged for the architect. The developer works in the checkout, leaves everything unstaged and uncommitted, saves the base `--list` first, creates the five files, deletes `tests/emulator_render.rs` last, and writes the plan to `target/scratch/3j73-dev-plan.md`.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant Claude (a2amx-consultant, harness `claude`; its report does not state the model id); developer harness `agy`, planning, working and advisor models Gemini 4 Hydrogen (Medium) as it reported; tester harness `omp`, model `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. One fix request to the developer after the architect's CodeScene compare (the named constant below).

Result: CodeScene `scripts/codescene-count.sh scan --index` of the staged tree against `target/scratch/base-3j72` (base `4e93fe6`): 661 to 648 (tests 609 to 596; src 32 and other 20 unchanged). `tests/emulator_render.rs` cleared Code Duplication 3, Large Assertion Blocks 9 (all of them, including the three row-4 literal blocks, because the rule is relative to file size), Large Method 2 and Low Cohesion 1. Added: two Code Duplication findings in `full_render.rs` (`default_origin_full_render_preserves_original_bytes` and `shifted_origin_full_render_positions_every_row`, lines 18 and 29, the two origin variants of one shape). Accepted, see `docs/cs-false-positive-candidates.md` row 19; a table would hide the names the two tests carry. Fresh checks by the architect on the staged tree: `cargo fmt --check`, `git diff --cached --check`, `git diff --check`, `cargo clippy --all-targets -- -D warnings`, full `cargo test` (2099 passed, 0 failed, 3 ignored, the sum of the passed fields of the `test result` lines; the developer's count is the same), `cargo test --test emulator_render` 36 tests with `--list` equal to the base minus the two old names plus the twelve new ones (`comm` on the sorted lists). Architect mutants on the checkout, restored by checksum: mouse previous-mode-off branch removed (killed by `update::mouse_mode_changes_switch_off_the_previous_mode_and_a_full_render_restates_the_current_one` and `mirror::mouse_mode_transitions_cover_click_motion_and_off`), the scrolled-viewport early return in `render_update` removed (killed by two `scroll::` tests), clear-to-end-of-line condition `<` to `<=` (killed by three `full_render::` tests). Tester: all assigned and 14 exploratory mutants killed except the survivors below; static comparison found 20 moved bodies byte-identical, six helper substitutions only and no dropped or weakened assertion.

Survivors, named: (1) dropping the `!cursor_changed &&` conjunct of `is_synthetic_cursor_damage` (`src/emulator.rs:570`): equivalent, `raw_cell_unchanged` already compares the raw cursor with the last one, so a cursor move never reaches the conjunct. (2) Forcing `raw_cell_unchanged` to true (spec 5 expected the write-and-step-back and erase tests to fail): they do not, and neither did the old combined test (the same assertions); five combining and mirror tests kill it. (3) Tester exploratory mutants M15 (a false `cursor_changed`), M18 (the synthetic right-bound equality) and M19 (the synthetic branch forced): no test fails; none is on a delivery or security path. (2) and (3) are one gap in committed code: the synthetic cursor damage of alacritty has no test that observes it; recorded in `docs/verification-debt.md`.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Claude) | the last damage bullet said "the setup of the previous test"; the previous bullet was the wide-glyph 4 by 1 emulator, so a developer would build a setup that cannot reach row 2 | the bullet names `a_combining_mark_updates_its_base_cell_and_puts_the_cursor_after_it` |
| Draft review | consultant | the moved test was named `unsupported_query_and_title_side_effects_ignored`; the real name has `_are_ignored`, so the `--list` check would fail | name fixed in two places |
| Draft review | consultant | Why claimed no test mixes the three helper families beyond `SIZE`; six tests mix `contains_escape` and `assert_same_screen` (written from recall, a read falsifies it; architect miss) | Why rewritten around what the tests pin |
| Draft review | consultant | the liveness rule "fails on at least one mutant" is met by any cursor or keypad swap, which breaks every literal | rule changed to a mutant of the test's own behavior; two targeted mutants added |
| Draft review | consultant | `assert_contains_escape` placed in `main.rs` while its three callers are all in `full_render.rs`; "Six tests assert starts_with" is six asserts in five tests; SGR table keeps its own `starts_with`; line 193 to 195 wording; mutant site lines | placement, counts and wording fixed |
| Implementation, tester pass | developer and tester | two spec mutants were not valid: dropping `!cursor_changed &&` is equivalent, and the forced `raw_cell_unchanged` does not fail the write and erase tests; the architect took the consultant's inferred mutants (4a, 4b, 5, marked "inferred") into the spec without walking them through the code (architect and consultant review miss; the check that would have caught it is walking each mutant through `is_synthetic_cursor_damage` and the old test) | recorded here, not amended (a locked spec needs no amendment for a mutant plan); survivors named above |
| Architect review | architect | the staged tree added four Code Duplication findings in `full_render.rs` (lines 14, 25, 98, 115) | a fix request: the 90-character mode-reset tail of the two wide-glyph tests became `DEFAULT_MODES_RESET`; two findings cleared; lines 18 and 29 stay (accepted above) |

Change tags: the four-module split (full_render, update, mirror, scroll), the twelve named tests from the two Large Methods, `assert_render_starts_with` and `assert_contains_escape` (one failure message instead of three spellings), the SGR table `(seq, sgr)` with its format template: `engineering` (the Large Methods held unrelated behaviors behind one name; the split follows what each test pins, which the consultant confirmed independently of the finding). `DEFAULT_MODES_RESET`: `engineering`, prompted by a finding the helper substitution had exposed; it names a 90-character literal that two tests spelled out, and the literal stays in the source. No `cs-driven` change that is harder to read. Marginal: `unsupported_query_and_title_side_effects_are_ignored` stays in `update.rs` as the one test about bytes `feed` returns, parked there to keep the scope (its natural home is `tests/emulator_roundtrip.rs`, a later spec).
