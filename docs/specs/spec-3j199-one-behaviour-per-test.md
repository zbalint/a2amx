# Spec 3j199: one behaviour per messaging and picker test

## 0. Status

LOCKED.

Scope: `tests/messaging/limits_and_envelopes.rs`, `tests/picker/view.rs`. Tests only; no `src/`
change. Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Five tests each check behaviours that do not depend on one another, so a failure's test name does not
say what broke and the first failure hides the rest. A sixth (E73) checks one behaviour but repeats
the initialization test's expected layout literally. Ledger E63, E64, E67, E69, E72, E73. Every
assertion and literal is kept unless §3 says otherwise; the only new assertions are the ones §3 names.

Rejected: helpers that only shorten assertion runs (they hide the finding, not the mix of concerns).

## 2. `tests/messaging/limits_and_envelopes.rs`

- `message_validation_uses_spec_precedence_and_codes` becomes
  `message_validation_rejects_bad_input_with_its_code` (the case table and the two envelope-tag
  error texts) and `message_validation_accepts_near_misses_and_size_boundaries` (the five `is_ok`
  checks, with their comment).
- `envelope_rendering_and_paste_are_byte_exact` becomes
  `worked_envelope_renders_byte_exactly_with_its_paste_length` (the worked envelope and both lengths),
  `envelope_escapes_attributes_and_leaves_the_reply_address_raw`,
  `system_envelope_says_it_cannot_be_replied_to` and `only_the_daemon_session_has_system_origin`
  (the three `origin_of` checks).
- `bot_origin_and_envelope_are_exact` becomes `bot_and_human_senders_are_remote` (`origin_of` and
  the four `is_remote_sender` checks) and `bot_envelope_is_byte_exact`.

## 3. `tests/picker/view.rs`

- A function returns the expected lines of the fixture opened on `s1` (all teams folded, `(no team)`
  open): the literal now in `picker_view_initializes_folded_team_sections_and_current_selection`,
  which then compares against the function.
- `picker_view_toggles_headers_and_folds_from_a_session` becomes
  `picker_view_select_on_a_header_unfolds_its_team` (Home, Select, the full line list, selected line
  0), `picker_view_unfold_and_toggle_from_a_session_change_nothing` and
  `picker_view_fold_from_a_session_folds_its_team`. A function returns the view with `alpha` open
  and the cursor moved to `s2` for the last two, keeping the Home, Select and Move return checks.
  The no-op test asserts, after Unfold and again after Toggle, that the lines are unchanged and `s2`
  is still selected.
- `picker_view_filter_text_lands_on_a_header_select_ignores_and_start_filter_clears_it` becomes
  `picker_view_select_on_a_filtered_header_is_ignored` and
  `picker_view_start_filter_again_clears_the_query`. A function returns the view filtered to `al`
  with the header selected, keeping the assertions on the way (return values, query, selection). The
  first test then also applies Cancel and compares the lines with the expected-lines function:
  filtering forces teams open, so a fold saved by Select only shows after the filter is cleared.
  The second no longer runs after a Select.
- `picker_view_backspace_to_empty_uses_reconcile_empty_with_folded_team`: replace its literal with
  the expected-lines function. It is not split.

## 4. Out of scope

Other tests in the two files, `src/`, the ledger, changelog.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test messaging -- --list` and `--test picker -- --list` differ from before only by
  the names in §2 and §3.
- CodeScene compare as in spec 3j196: the findings for the six rows are gone and no row is added.
- The tester checks that every old assertion and literal still exists, and in scratch breaks, one at
  a time, each of which must fail the named test:
  double-quote escaping in `src/messaging/envelope.rs` (the attribute-escape test); the bot arm of
  `is_remote_sender` (`bot_and_human_senders_are_remote`); Fold from a session skipped in
  `src/picker.rs` (the fold test); Toggle from a session resetting the cursor to `s1` (the no-op
  test); Select on a filtered header calling `fold_header(.., PickerAction::Toggle)` (the
  filtered-header test); folds cleared after `reconcile_empty` on the Backspace path only (the
  backspace test). None of these mutants reaches the daemon or re-executes the binary (isolated).

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| no code calls or names the old tests; only their definitions and the historical rows in `docs/cs-false-positive-candidates.md` | `rg` | probed |
| the view of `picker_fixture()` opened on `s1` equals the literal list at the end of the E73 test | `view.rs:53-66`, `:324-337` | read |
| after Select on a filtered header, Cancel restores that same layout | throwaway test in a scratch copy | probed, passed |

## Amendment 1: keep the six tests whole (replaces §2, §3 and the split parts of §1 and §5)

Why: the finished split cleared none of the six findings and added three (170 to 173): the rule
fires on a run of assertions inside a function, so each split test and setup helper was flagged
again. The split is dropped. The only new assertions are the ones named below: the lines and
selection that `assert_ignored` compares per action, the unselected session on the opened header,
the three Backspace setup results, and the folded layout after the filter restarts. The six tests keep their names; no test is added, removed or renamed.

`tests/messaging/limits_and_envelopes.rs`:
- `message_validation_uses_spec_precedence_and_codes`: the five accepted inputs become one
  `(subject, message)` table looped like the rejected table above it, with the near-miss comment on
  its row and a failure message naming the input.
- `envelope_rendering_and_paste_are_byte_exact`: bind each rendered envelope (and the two long
  expected strings) before its `assert_eq!`; the three `origin_of` checks become a
  `(session, expected)` loop.
- `bot_origin_and_envelope_are_exact`: the four `is_remote_sender` checks become a
  `(sender, expected)` loop; bind the rendered envelope before comparing it.

`tests/picker/view.rs`:
- `s1_initial_lines()` returns the layout of the fixture opened on `s1`; the initialization test and
  the Backspace test compare with it.
- `assert_ignored(view, action)` (`#[track_caller]`): the action returns `None` and leaves the lines,
  selected line and selected session unchanged. Used for Unfold and Toggle from a session and for
  Select on a filtered header.
- `picker_view_toggles_headers_and_folds_from_a_session`: name the expected lines `alpha_open` and
  `folded_alpha`; check line and selection with `assert_selection`.
- `filter_al(view)` applies StartFilter, `a`, `l`, asserting each returns `None` with the action in
  the message; the filter test and the Backspace test use it.
- `picker_view_filter_text_lands_on_a_header_select_ignores_and_start_filter_clears_it`:
  `assert_ignored` Select; StartFilter and its checks as before; then compare the lines with
  `s1_initial_lines()`. Restarting the filter empties the query, so a fold saved by Select shows.

Acceptance replaces the list and CodeScene items of §5:
- `cargo test --test messaging -- --list` and `--test picker -- --list` are unchanged.
- CodeScene compare: the findings for E63, E64, E67 and E69 are gone and none is added. E72 and E73
  keep one finding each: clearing them needed an assertion bound to a variable only to break the
  run. Both rows stay open; they are not false positives by this spec.
- The tester checks that every old assertion and literal still exists, and breaks, one at a time and
  isolated, each of which must fail the named test:
  1. double-quote escaping (`src/messaging/envelope.rs`): `envelope_rendering_and_paste_are_byte_exact`;
  2. the bot arm of `is_remote_sender`: `bot_origin_and_envelope_are_exact`;
  3. Fold from a session skipped: `picker_view_toggles_headers_and_folds_from_a_session`;
  4. Toggle from a session moving the cursor to `s1`: the same test;
  5. Select on a filtered header calling `fold_header(.., PickerAction::Toggle)`:
     `picker_view_filter_text_lands_on_a_header_select_ignores_and_start_filter_clears_it`;
  6. folds cleared after `reconcile_empty` on the Backspace path:
     `picker_view_backspace_to_empty_uses_reconcile_empty_with_folded_team`;
  7. `subject.len() > MAX_SUBJECT_BYTES` to `>=` (`src/messaging/validation.rs:149`):
     `message_validation_uses_spec_precedence_and_codes`.

Probed: a scratch trial of exactly this shape, scanned with `cs check`, cleared E63, E64, E67 and
E69 with nothing added, and passed both test files (80 and 36). An earlier variant showed the picker
file as fully clean only because it fell below the scanner's file-level reporting threshold.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0; amendments: 1. The amended shape is tagged
`engineering` by the consultant, except two changes it tagged `cs-driven` (a duplicated loop and a
redundant Cancel step), both removed. Final run by the architect: 2387 passed, 0 failed, 3 ignored;
fmt and clippy clean; CodeScene 170 to 166, no new finding. All mutants caught (tester: the seven of
Amendment 1; architect: a `system` origin for an empty sender, StartFilter keeping the query).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the split lost the check that would catch a cursor reset, and could not see a fold saved while filtering; one split was not worth it; a claim about test names was false | added checks, E73 share only, claim corrected |
| architect review | architect | the finished split cleared none of the six findings and added three (170 to 173); the draft's CodeScene criterion had never been tried against the shape | candidate not accepted; Amendment 1 keeps the tests whole |
| trial | developer, architect | a trial showed the picker file fully clean only because one extra binding took it under the file-level reporting threshold; the architect reported that result onward before checking it | binding dropped, E72 and E73 left open, report corrected |
| amendment review | consultant | new assertions not all listed, mutant targets still named the split tests, a duplicated loop and a redundant Cancel step | amendment rewritten |
