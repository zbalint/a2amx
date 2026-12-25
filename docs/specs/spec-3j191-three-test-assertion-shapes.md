# Spec 3j191: three tests that hide what they check

## 0. Status

LOCKED. Scope: `tests/prefix.rs`, `tests/picker/view.rs`, `tests/discord/rest.rs`. Does not touch
production code, other tests, `docs/cs-false-positive-candidates.md` (the architect updates it),
`CHANGELOG.md` or `AGENTS.md`. Location: main checkout, branch `develop`. Context:
`a2amx-codescene-triage-2026-12-22`.

## 1. Why

Three CodeScene findings recorded as exceptions are real readability or test-strength debt, so
they are reopened. No behaviour changes; only tests change.

- `recognizes_each_command` checks four prefix commands one by one and four more in a table. One
  table says the same thing once.
- The picker test for ignored filter keys asserts state only after `Char` and then `Backspace`. A
  picker that wrongly accepted both would add a character and remove it again, and the test would
  pass.
- The Discord creation test checks two operations, a category and a channel, in one scripted run
  where the second depends on the position of the first one's replies.

## 2. `tests/prefix.rs`, `recognizes_each_command`

One `for (key, command)` loop over eight rows, in this order: `d` Detach, `w` SessionPicker, `[`
ScrollMode, `r` Release, `1` TeamMember(1), `9` TeamMember(9), `n` TeamNext, `p` TeamPrev. One
machine for all rows, as today. The assertion in the loop is today's loop assertion.

## 3. `tests/picker/view.rs`

Replace `picker_view_ignores_filter_keys_outside_filter_mode_and_backspace_on_an_empty_query`
with, at its place:

```rust
#[track_caller]
fn assert_unfiltered_on_s1(view: &PickerView, filter_mode: bool) {
    assert_eq!(view.filter_mode(), filter_mode);
    assert_eq!(view.query(), "");
    assert_eq!(view.selected_session(), Some("s1"));
}
```

- `picker_view_ignores_filter_keys_outside_filter_mode`: a fresh
  `PickerView::new(picker_fixture(), "s1")`; for `Char(b'a')` then `Backspace`, assert
  `apply(action, 5)` is `None`, then `assert_unfiltered_on_s1(&view, false)`, inside the loop.
- `picker_view_ignores_backspace_on_an_empty_query`: a fresh view; `StartFilter` returns `None`;
  `assert!(view.filter_mode())` stays right after it, as today; `Backspace` returns `None`; `assert_unfiltered_on_s1(&view, true)`.

No other test in the file changes and none starts using the helper.

## 4. `tests/discord/rest.rs`

Replace `rest_creates_a_missing_category_and_channel` with, at its place,
`fn listing_without_the_requested_names() -> HttpReply` (today's `other_listing` value) and:

| Test | Scripted replies | Asserts |
| --- | --- | --- |
| `rest_creates_a_missing_category` | that listing, `{"id":"8"}` | `ensure_category("missing")` is `8`; `requests[1]` (the one after the `GET`) is `POST`; its body, parsed as JSON, is `{"name":"missing","type":4}` |
| `rest_creates_a_missing_channel` | that listing, `{"id":"9"}` | `ensure_text_channel("6", "new-agent")` is `9`; `requests[1]` is `POST`; its body, parsed as JSON, is `{"name":"new-agent","type":0,"parent_id":"6"}` |

The existing helper `assert_creates_agent_text_channel_under_category_6` is not changed or reused.

## 5. Out of scope

Every other finding in these three files, production code, and any new shared test module.

## 6. Acceptance

1. `cargo test --test prefix --test picker --test discord`, `cargo clippy --all-targets -- -D
   warnings` and `cargo fmt --check` pass. Full `cargo test` passes (architect).
2. `cs check tests/prefix.rs`, then `tests/picker/view.rs`, then `tests/discord/rest.rs` (measured on a scratch copy of these shapes at `ebdb72b`):
   - `tests/prefix.rs`: score 10.00, no findings (today 9.38, four).
   - `tests/picker/view.rs`: score 8.81 and five Large Assertion Blocks findings, none in the two
     new tests (today 8.28, including Duplicated Assertion Blocks).
   - `tests/discord/rest.rs`: none of its findings names either new test (the one for the old test
     goes).
3. The implementation diff touches only the three files (the owner's `AGENTS.md` edit is already in the tree). No test other than the three replaced is edited.
4. Mutation check, scratch copy only, all seven isolated (none re-executes the binary):

| Mutant | Must fail |
| --- | --- |
| `src/prefix.rs`: each of the `d`, `w`, `[`, `r` arms mapped to another command, one at a time | `recognizes_each_command` |
| `src/picker.rs`: remove the `filter_mode` condition from both `type_char` and `erase_char` together | `picker_view_ignores_filter_keys_outside_filter_mode` (the old test passes on this mutant) |
| `src/discord.rs`: category body `"type": 4` changed to `"type": 0` | `rest_creates_a_missing_category` |
| `src/discord.rs`: channel body `parent_id` value changed to the literal `"7"` | `rest_creates_a_missing_channel` |

The picker mutant is the reason for the change: run the old test against it on a scratch copy of
`ebdb72b` and report that it passes there.

## 7. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `type_char` and `erase_char` are the only guards against editing the query outside filter mode | `src/picker.rs` `type_char`, `erase_char`, the `Char` and `Backspace` arms that call them | read |
| The old picker test passes with both guards removed, when keys go straight to `apply` | `s1` is named `base`, which matches `a`, so it stays selected through both reconciliations; `Backspace` restores the empty query | traced by the consultant; acceptance 4 runs it |
| The old test names are referenced only in docs | grep over `*.rs` and `*.md` | probed |
| Finding and score numbers in acceptance 2 | scratch repository at `ebdb72b` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium) for planning, working and advisor; tester
`opencode-go/deepseek-v4.1-flash`. BLOCKED/amend cycles: 0. All three changes are tagged
`engineering` by the consultant's design read.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft dropped the `filter_mode` assertion right after `StartFilter`, so a late mode change could hide a failed precondition | assertion kept |
| draft review | consultant | the draft did not fix the request index, the mutant values, the isolation marks or what "the diff" meant beside the owner's `AGENTS.md` edit | spec states them |

Mutants: the seven in §6 were killed by the developer and by the tester, and the old picker test
passed the picker mutant at `ebdb72b`. The tester added nine; one survived (removing only the
`filter_mode` condition of `erase_char`), equivalent: the query is non-empty only in filter mode.
The architect reran two and added two (empty `Backspace` dropping the selection, an extra channel
body field), all killed. Architect checks on the accepted tree: `cargo test` 2378 passed, 0
failed, 3 ignored; clippy and fmt clean; `cs check` as in §6.
