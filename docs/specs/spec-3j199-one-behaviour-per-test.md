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
| the view of `picker_fixture()` opened on `s1` equals the literal list at the end of the E73 test | `view.rs:53-64`, `:316-328` | read |
| after Select on a filtered header, Cancel restores that same layout | throwaway test in a scratch copy | probed, passed |
