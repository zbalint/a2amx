# Spec 3j202: one drop-before-sentinel check and tagged-send tests split by outcome

## 0. Status

LOCKED.

Scope: `tests/slack/bots.rs`. Tests only; no `src/` change. Main checkout, branch `develop`, base
`b850bf3`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Two tests repeat "a dropped event, then a human sentinel, then only the sentinel arrives and both are
acked" ("only" meaning it is delivered first; nothing asserts that no later event follows). The two `send_tagged` tests each mix refusal of bad recipients with formatting of a good
send. Ledger E171-E175. Rejected: a `send_tagged_text` helper (raises a new String Heavy finding); an
actor type (clears nothing on its own); splitting the two formatting cases into two tests (the
duplication stays without that helper).

## 2. The drop check

`async fn assert_dropped_before_sentinel(dropped: Value, sentinel_ts: &str, allowed: &[(&str,
&str)])`: watches `dropped` followed by the sentinel `message_envelope("e2", "UHUMAN123",
"C12345678", "sentinel", sentinel_ts)`; asserts the first event's text is `sentinel`, its `bot` is
`None`, and acks `["e1", "e2"]`. The dropped envelope therefore carries id `e1`; say so in a comment.
Used by `unlisted_bot_is_dropped_when_only_another_bot_is_allowed` and
`own_user_id_is_dropped_even_when_listed_in_allowed_bots`, each keeping its dropped envelope,
timestamps and allow list. The second test gains the `bot == None` assertion.

## 3. The tagged-send tests

The two `send_tagged_...` tests become:

- `send_tagged_rejects_empty_and_invalid_user_ids`: recipients `["bad-id"]`, `[]`, `["UOWNER123",
  "bad-id"]`, each with body `hello` in `C12345678`, each `Err(SlackError::Invalid("user_id"))`; no
  request reaches the fake.
- `send_tagged_formats_mentions_in_order_and_escapes_body`: a two-row table (recipients, body,
  expected text) holding the two successful sends and their literals, each with its own fake and
  client, sent through `ChatProvider::send_tagged`, read with `single_request_fields` (exactly one
  request), asserting `channel` and `text`.

Every literal of the old tests stays. One empty-request-log check covers the three refusals (the fake
only appends). No longer covered: a good send on the same client after a refusal; the refusal returns
before any I/O or state change.

## 4. Out of scope

Every other test in the file. E173 (`bot_raw_mention_of_other_user_is_dropped`) is not edited; its
finding goes because the tests it was paired with change, and the review record and ledger say so.
Sibling files, `src/`, ledger, changelog.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test slack -- --list` differs from HEAD only in the two replaced names; 97 tests.
- CodeScene compare: the findings for E171-E175 are gone and none is added.
- The tester checks every old literal and assertion is kept (the two log checks as one), and runs
  these mutants, each isolated, one at a time, in `src/` of a scratch copy, bounded and watched as
  usual; none re-executes the binary.
  - `src/slack/watch.rs:352`, a miss falls back to the first allow-list entry: the unlisted-bot test
    sees `from unlisted bot` first.
  - `src/slack/watch.rs:348`, the own-user comparison removed: the own-user test sees `self echo`.
  - `src/slack.rs:275`, `any` made `all`: the rejects test fails on the mixed row. Separately, the
    `is_empty` check removed: it fails on `[]`.
  - `src/slack.rs:278`, recipients reversed: the formats test fails on row 2's text.
  - `src/slack.rs:279`, the raw body used: the formats test fails on row 1's text.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| a drop test sends a bot event then a human sentinel, expects the sentinel first and both acks | `tests/slack/bots.rs:89-116,163-191` | read |
| each send test mixes refused recipients with one successful send | `tests/slack/bots.rs:193-252` | read |
| a refusal returns before any I/O | `src/slack.rs:275-277` | read by consultant |
| the shape clears the five findings and adds none (file 10.00) | `cs check` in scratch | probed by developer |
| the trial passes `slack` (97), fmt and clippy | scratch trial | probed by developer |
| a `send_tagged_text` helper raises String Heavy | ablation | probed by developer |

## Amendment 1

The trial behind section 6 was scanned before `rustfmt`; once formatted, E171 and E172 stay flagged.
(1st BLOCKED.) Section 1's rejection of an actor type is withdrawn: on the formatted file, with the
drop check, it is what makes all five findings go, and it replaces the nested
`from_bot(message_envelope(..), id)` construction E173 names.

- Add `struct Actor { user_id: &'static str, bot_id: Option<&'static str> }` with `const fn human`,
  `const fn bot` and `fn say(&self, id, text, ts) -> Value` (channel `C12345678`; sets `bot_id` when
  present).
- Every envelope in the file is built with `say`, the drop check's sentinel included; `from_bot` is
  removed. User ids, bot ids, envelope ids, texts and timestamps stay as literals at their use.
- Sections 2 and 3 are otherwise unchanged. This replaces section 4's first two sentences in full:
  other tests are edited for this one construction change only, their assertions unchanged, and E173
  (`bot_raw_mention_of_other_user_is_dropped`) is itself edited, so its row is recorded as fixed by
  that edit together with the drop check.
- Section 6's first row describes the unformatted trial and is superseded by the table below.
- Acceptance adds: the CodeScene result is read from the `rustfmt`-formatted file.

| claim | where | verified |
| --- | --- | --- |
| the formatted file with `Actor` scores 10.00, passes `slack` (97), fmt, clippy | `target/scratch/3j202-trial2` | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 1; amendments: 1. The final shape is tagged
`engineering` by the consultant. Final run by the architect: 2387 passed, 0 failed, 3 ignored; fmt
and clippy clean; CodeScene 158 to 153, no new finding. All mutants caught (tester: the six of
section 5; architect: dropped events not acknowledged, which failed both drop tests).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| trial | developer | a `send_tagged_text` helper raised a new String Heavy finding | dropped; the two successful sends became a table |
| draft review | consultant | the trial path in the request was wrong; the draft lacked the existing-code claims and the one merged log check | corrected before lock |
| implementation | developer | the trial had been scanned before `rustfmt`; formatted, E171 and E172 stayed. Architect and consultant accepted the scan without repeating it | BLOCKED, Amendment 1; CodeScene results are read from formatted files |
| amendment review | consultant | the amendment left section 4's instruction about E173 standing | superseded in the amendment |
