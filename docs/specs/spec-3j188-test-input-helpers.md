# Spec 3j188: name the two repeated steps in the agy wiring and envelope property tests

## 0. Status

LOCKED. Scope: `tests/agy_wiring.rs`, `tests/prop_messaging.rs`. Does not touch `src/`, other
tests, or `AGENTS.md`. Location: main checkout, branch `develop`. Context:
`a2amx-test-helpers-3j188-2026-12-24`.

## 1. Why

CodeScene reports duplication in both files. Read as code: most `agy_wiring` tests spell the
same ten-line `wire_agy_argv` call to pass one `--settings` object, so the object under test is
buried; `prop_messaging` writes the "printable ASCII without `<`" mapping twice and has
`full_subjects`, which is `printable_text(1..=200)` under another name.

## 2. `tests/agy_wiring.rs`

Add one helper next to `settings`: it takes the user's settings (`serde_json::Value`) and the
Gemini directory (`&Path`), the settings by reference (`&serde_json::Value`), calls `wire_agy_argv` with `["agy", "--settings", <settings>]`,
program `/x/a2amx` and working directory `/work`, and returns the call's `Result` unchanged.
Name it `wire_settings`.

Use it at every call that passes exactly those arguments, `rejected_settings_message`
included (it keeps its name and signature). Calls with another working directory, another
program path or without `--settings` stay as they are. So does the call in
`an_existing_rule_or_workspace_behind_other_entries_is_not_duplicated`: its assertion depends on
the working directory `/work` matching an entry of its input, which the helper would hide. No assertion, literal, temp-directory
lifetime or test name changes; each `.unwrap()` / `.unwrap_err()` stays at the call site.

## 3. `tests/prop_messaging.rs`

- Add `fn printable_except_less_than(index: u8) -> char`: the character `0x20 + index`, skipping
  `<` (indexes at and after `<` move up by one); `index` is below 94. One comment may say why `<`
  is skipped (so generated text cannot form an envelope tag by accident).
- `safe_subjects` uses it with `byte % 94`; `safe_bodies` keeps its `'\n'` and `'\t'` arms and
  matches on `byte % 96` and passes `residue - 2` in the
  remaining arm.
- Delete `full_subjects`; its callers use `printable_text(1..=200)`.

Every strategy produces the same value for the same input bytes as before.

## 4. Out of scope

Other duplication findings, including the two canonical-path tests in `agy_wiring.rs`; property
bodies; `.proptest-regressions` files.

## 5. Acceptance

1. `cargo test --test agy_wiring --test prop_messaging`, `cargo clippy --all-targets -- -D
   warnings`, `cargo fmt --check` pass. Full `cargo test` passes (architect).
2. Same test names and counts before and after in both targets.
3. The generator mapping is shown unchanged: a throwaway check in `target/scratch/3j188/`
   compares, separately for subjects and for bodies, the old and the edited expression for all
   256 byte values.
4. CodeScene: no added finding; record which findings clear (architect). A finding that stays
   is not a failure and gets no further change.

## Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `full_subjects` differs from `printable_text` only in its fixed range | `tests/prop_messaging.rs:26-41` | read |
| the two mappings use one alphabet: a body residue `r >= 2` gives the character of subject index `r - 2` | `tests/prop_messaging.rs:8-24,43-62` | read |
| `full_subjects` has two callers | `rg full_subjects`: lines 163, 277 | probed |
| `--settings` calls to replace are a subset of lines 97-375 of `agy_wiring.rs` | `rg '"--settings"' tests/agy_wiring.rs` | probed |
