# Spec 3j82: Claude readiness tests split into ready, composer_empty and paste_view modules, the long composer test split by behavior, the repeated screen-and-ready call gets a name

## 0. Status

LOCKED. Context `a2amx-claude-readiness-tests-3j82-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `993384d`. Test-only.

Scope (may be edited): `tests/messaging/claude_readiness.rs` (becomes the parent); new `tests/messaging/claude_readiness/ready.rs`, `composer_empty.rs`, `paste_view.rs`.
Does not touch: `src/`, `tests/messaging/main.rs` (it has `mod claude_readiness;`), `agy_readiness.rs` (own `agy_screen_from`), other specs.

## 1. Why

`tests/messaging/claude_readiness.rs` (584 lines, 17 tests) has 10 CodeScene findings at base `target/scratch/base-3j81` (578 total): Low Cohesion (line 1); Large Method `claude_composer_empty_accepts_only_a_blank_composer` (171, 172 lines) and `claude_readiness_and_composer_empty_characterize_edge_guards` (493, 81 lines); Code Duplication at 367, 379, 414, 427, 440, 452, 465 (the small `rejects_*` tests, each `rules`, one `format!` frame, then `assert!(!harness::ready(Harness::Claude, &screen_from(frame.as_bytes()), false))`). The file holds three concerns: whether a Claude screen is ready (`harness::ready`), whether its composer is empty (`harness::claude_composer_empty`), and how a paste is shown (`harness::paste_view`, 4 tests). The call `harness::ready(Harness::Claude, &screen_from(x.as_bytes()), false)` is written 41 times and `claude_composer_empty(&screen_from(..), false)` 29 times; `screen_from` appears 57 times.

Alternatives rejected: folding the byte frames into tables (each frame is a worked example of one rule; the AGENTS.md standard keeps exact examples as written); a frame builder that assembles the escape sequences (it would recompute the bytes under test); moving the tests into `tests/harness_*` (no seam change).

## 2. Target shape

Parent `claude_readiness.rs` holds helpers only (no test): `mod paste_view; mod ready; mod composer_empty;`, `use super::*;`, the existing `screen_from` and `f1_bytes`, and two fixtures that name the repeated call:
- `fn claude_ready(frame: &str) -> bool` = `harness::ready(Harness::Claude, &screen_from(frame.as_bytes()), false)`;
- `fn composer_is_empty(frame: &str) -> bool` = `harness::claude_composer_empty(&screen_from(frame.as_bytes()), false)` (named so it does not share a name with `mod composer_empty`).
A call keeps the full form when it needs `scrolled` true, `Harness::Generic`, a `Screen` reused for both functions, or frames built from bytes (`f1_bytes`, `paste_off`). Probed counts: `claude_ready` replaces 16 calls (L371, 383, 399, 406, 419, 432, 444, 457, 470, the f2 (L24), f5 (L131), f6 (L142) and f3 (L163) frames inside kept tests, and the three kept edge-guard calls L497, L505, L531), `composer_is_empty` 12 (L179, 187, 195, 204, 212, 220, 228, 539, 547, 555, 563, 575); the developer confirms both lists before editing. `claude_readiness_rejects_each_non_ready_fixture` uses `claude_ready` for its four string frames (f2, f3, f5, f6) and keeps the full call for the byte frames and the scrolled one. `composer_empty.rs` mixes fixture calls and full calls on shared screens on purpose: a frame asserted for both verdicts stays one frame (the 12 `ready` asserts of the composer test, L243-L362, stay where their screen is; the full-form `ready` calls that stay are L17, L37, L44, L121, L150, L156, L158, L396, the 12 composer-test ones, and the 3 `Harness::Generic` ones).

`paste_view.rs` (3 tests): `claude_paste_view_expands_each_tab_to_four_spaces`, `claude_paste_view_escapes_wrapper_tags_only` (as they are) and `claude_paste_view_escapes_a_wrapper_tag_at_the_start_of_the_paste` (the last assert of the edge-guard test, L580).

`ready.rs` (15 tests): the 12 kept names `claude_readiness_accepts_idle_and_mid_turn_composers`, `claude_readiness_accepts_the_non_breaking_space_after_the_glyph`, `claude_readiness_rejects_each_non_ready_fixture`, `claude_readiness_rejects_a_hidden_nonempty_composer`, `claude_readiness_rejects_a_hidden_cursor_outside_the_composer_start`, `claude_readiness_rejects_a_hidden_empty_composer_with_guard_failures` (its scrolled assert keeps the full call; the dialog and paste-off frames use `claude_ready`), `claude_readiness_rejects_markerless_menu_row`, `claude_readiness_rejects_mcp_row_with_glyph_at_column_two`, `claude_readiness_rejects_a_slash_picker_row`, `claude_readiness_rejects_text_in_the_last_column`, `claude_readiness_rejects_a_plain_suggestion_without_an_inverse_cursor`, `generic_readiness_only_uses_bracketed_paste_and_scroll_state`; plus three new from the edge-guard test: `claude_readiness_rejects_a_glyph_on_the_top_row` (top_row_zero), `claude_readiness_rejects_a_non_space_after_the_glyph` (non_space_after_glyph), `claude_readiness_rejects_a_dialog_marker_above_the_composer` (dialog_marker).

`composer_empty.rs` (11 tests): `claude_readiness_accepts_an_empty_composer_with_a_hidden_cursor` (kept as is); the 172-line test split into five by behavior, bodies and asserts as in base (frames and cases listed here by their base variable names):
- `claude_composer_empty_accepts_a_blank_composer_and_rejects_typed_text`: empty, typed_after, typed_at_start, two_rows, spaces, nbsp, typed_inverse;
- `claude_composer_is_never_empty_when_scrolled_under_a_dialog_or_without_bracketed_paste`: the scrolled-true assert, dialog, paste_off;
- `claude_composer_with_a_hidden_cursor_is_ready_and_empty_only_when_nothing_is_typed`: hidden_inverse_blank, hidden_draft, hidden_leading_space, hidden_no_inverse, inverse_character;
- `claude_composer_dim_suggestion_is_ready_and_empty_and_a_typed_or_inverse_cell_is_not`: suggestion, mixed_attributes, plain_first_dim_tail, inverse_only;
- `claude_composer_chips_are_ready_but_not_empty_and_a_menu_row_is_neither`: pasted_chip, image_chip, menu;
and five from the edge-guard test: `claude_composer_empty_rejects_a_cursor_in_column_three` (col_three), `claude_composer_empty_rejects_an_inverse_first_cell_followed_by_plain_text` (inverse_with_non_dim), `claude_composer_empty_rejects_an_inverse_first_cell_without_a_dim_tail` (inverse_without_dim), `claude_composer_empty_rejects_an_inverse_non_breaking_space_with_a_dim_tail` (inverse_nbsp_with_dim), `claude_composer_empty_rejects_an_inverse_first_cell_with_a_dim_marker` (the `[Image #1]` / `[Pasted text #1]` loop).

Dropped as exact duplicates, recorded in the review record: the edge-guard cases `nbsp_after_glyph` (same bytes, call and expected value as `claude_readiness_accepts_the_non_breaking_space_after_the_glyph`) and `rule_only_above` (same as `f5` of `claude_readiness_rejects_each_non_ready_fixture`). The two duplicates inside the composer test (`hidden_no_inverse` repeats `plain_space`; the `menu` ready assert repeats `claude_readiness_rejects_markerless_menu_row`) stay inside their behavior groups.

Test count: 17 to 29 (parent 0, `paste_view` 3, `ready` 15, `composer_empty` 11); removed exactly `claude_composer_empty_accepts_only_a_blank_composer` and `claude_readiness_and_composer_empty_characterize_edge_guards`; added exactly the 14 new names above (1 + 3 + 5 + 5, namely the paste_view one, the three ready ones, the five groups, the five edge ones), the 15 kept names unchanged; 17 - 2 + 14 = 29.

## 3. Expected stays

Large Assertion Blocks may remain where a single frame is many escape bytes; Code Duplication between the frames sharing the `rules` prefix stays unless the probe says otherwise: the frames are the examples under test.

## 4. Acceptance

Same checks as 3j81 §4: fmt, clippy, `git diff --check`, `cargo test --test messaging`, the full suite with a saved log, `--list` comparison with names, every distinct (frame, function, scrolled, expected) tuple of the base present once (the two dropped duplicates named in §2 excepted), no file over 1,000 lines, `cs check` per file, the architect's staged scan against `target/scratch/base-3j81`, the tester's mutation pass on `src/harness.rs` readiness (`ready`, `claude_composer_empty`, `paste_view` guards: top row, glyph position, nbsp, rules above and below, dialog marker, bracketed paste, scroll, cursor column, inverse and dim cells, chips, last column, picker row, mcp row, menu row).

## 5. Claims

| Claim | Where | How |
| --- | --- | --- |
| 584 lines, 17 tests, 10 findings | `wc -l`, `rg -c '^#\[test\]'`, `base-3j81/findings.tsv` | probed |
| 41 `harness::ready(`, 29 `claude_composer_empty(`, 57 `screen_from(` | `rg -c` | probed |
| nothing else uses `claude_readiness`' helpers; `agy_readiness.rs` has its own | `rg screen_from tests` | probed |
| the 17 test names and the line ranges named in §2 | file | read |

## Amendment 1 (BLOCKED round 1)

The developer found that the `claude_ready` call-site list of section 2 adds up to 16, not 18 (9 lines + 4 frames in kept tests + 3 edge-guard calls), and that the composer test has 12 `ready` asserts, not 13. Both counts are corrected in section 2 and were probed against `tests/messaging/claude_readiness.rs` (16 listed lines are string-frame `harness::ready(` calls; 12 `harness::ready(` calls in lines 243-362; 41 in the file). `claude_readiness_accepts_the_non_breaking_space_after_the_glyph` keeps its byte-frame call (L121). No other rule changes; the 18 came from the consultant's review arithmetic and the architect did not recount (architect miss).

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5` (a2amx-consultant, harness `claude`); developer harness `agy`, planning, working and advisor Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 1 (Amendment 1; the tester's BLOCKED was not a contradiction, see the table).

Result: `tests/messaging/claude_readiness.rs` 584 lines to a 25-line parent (`screen_from`, `f1_bytes`, `claude_ready`, `composer_is_empty`) plus `claude_readiness/paste_view.rs` (67), `ready.rs` (173) and `composer_empty.rs` (264); 17 tests to 29 (2 removed, 14 added). Two edge-guard cases were dropped as byte-identical duplicates, verified by the architect and the tester: `nbsp_after_glyph` (same frame and assertion as `claude_readiness_accepts_the_non_breaking_space_after_the_glyph`) and `rule_only_above` (same as frame f5 of `claude_readiness_rejects_each_non_ready_fixture`). CodeScene 578 to 568: the file's 10 findings cleared, none added. `cs check` 10.00 on all four files.

Time: developer round about 26 min including the BLOCKED cycle; tester round about 91 min (12:27 to 13:58), including its false BLOCKED.

Mutants: tester 20 of 20 killed on `src/harness.rs` (no survivor); developer 4 of 4 killed; architect 4 killed (NBSP dropped at the glyph check, composer cursor column 2 to 3, blank-row start column 2 to 3, `Esc to cancel` marker renamed). The last is killed by `tests/harness_infer.rs` (`needs_input_requires_both_claude_dialog_markers_on_one_row`) and survives in the readiness tests, base file included (one frame carries both markers); no ledger entry, since another test pins it.

Full `cargo test --no-fail-fast`: 2153 passed, 1 failed, 3 ignored. The failure, `confine::session_tokens_cannot_confine_and_admin_confine_rejects_invalid_targets` (`reset gate rejected step 1 of 1: screen not ready`, `tests/daemon/confine.rs:200`), is in a binary this change does not touch; it passed 10 of 10 alone. Recorded as a load-sensitive flake; no full-suite rerun was done after it.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | edge-guard test cases that duplicate existing tests, a test with no home, names that hid `ready` plus `composer_empty` asserts, fixture named like a module, base sha not pinned | folded into the lock (F1 to F9) |
| Implementation | developer | `claude_ready` replaces 16 calls, not 18; the composer test has 12 `ready` asserts, not 13 | Amendment 1 (`58a7024`); the consultant's list summed to 16 and the architect did not recount (architect and consultant miss) |
| Tester pass | tester | BLOCKED claiming `nbsp_after_glyph` is not a duplicate: it compared the wrong kept test (the hidden-cursor one) | architect compared the two frames byte for byte; the tester re-checked with the right pair and agreed (tester miss) |
| Architect review | architect | one full-suite failure in an unrelated daemon test | classified as a load flake, see Result |

Change tags: the three-way split, the two fixtures and the split of the two grab-bag tests: `engineering`. No `cs-driven` change.
