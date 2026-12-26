# Spec 3j207: named fields instead of five positional strings in the table tests

## 0. Status

LOCKED.

Scope: `tests/table.rs` only. Main checkout, branch `develop`, base `b299e1b`. Context:
`a2amx-codescene-triage-2026-12-22`. Reference: `target/scratch/3j207-trial/trial.diff` (its
`table.rs` part).

## 1. Why

`base_message(id, from, to, state, subject)` takes five strings in a row; a reader cannot tell
them apart at a call site and a swapped pair still compiles. Ledger E149. The neighbouring
`base_session` already gives defaults that a test then changes.

Rejected: struct update syntax (`..base_message("m_1")`), three new Code Duplication findings;
splitting the Discord headers test (ledger E182), which keeps its finding.

## 2. Change

`base_message(id: &str) -> MessageInfo` with `from` `"a@h"`, `to` `"b@h"`, `state` `"held"`,
`subject` `"hi"`, the rest as now. Each caller sets by field only what differs from those
defaults, so that every `MessageInfo` passed to `format_messages_table` has the same value in
every field as today. No expected string changes and no assertion
expression changes: the one-row test keeps a local `messages = [message]` and still passes
`&messages`, as the two-row test does.

## 3. Out of scope

`base_session`, every assertion, `src/`, ledger, changelog, `tests/discord/`.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test table -- --list` is unchanged.
- No expected literal in the diff changes.
- CodeScene compare on the formatted file: the Excess Number of Function Arguments finding is
  gone and nothing is added.
- Mutants, isolated, one at a time, in the test helper's defaults: `from`, `to`, `state`,
  `subject` each replaced by another string of the same width (`x@h`, `y@h`, `sent`, `yo`). Each fails at least one test, or is classified.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| `base_message` has nine call sites, all in `tests/table.rs` | `grep -rn base_message tests/` | read by architect |
| trial: table 13 passed, fmt and clippy clean, score 9.68 to 10.00 | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. The change is tagged `engineering` by the
consultant. Final run by the architect: 2388 passed, 0 failed, 3 ignored; fmt and clippy clean.
CodeScene 143 to 142, no new finding. All mutants caught (tester: the four helper defaults;
architect: the TO column printing the sender in `src/table.rs`).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the trial changed one assertion expression, which section 3 excludes | section 2 keeps the local `messages` array; corrected before lock |
| tester pass | tester | the first full test run hit the tool deadline at 53 of 75 suites | rerun to completion, not a product failure |
