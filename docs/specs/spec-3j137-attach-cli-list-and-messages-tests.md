# Spec 3j137: the attach CLI list and messages tests share one accepted-reply expectation and one session-row check, and the messages test is two tests

## 0. Status

LOCKED. Context `a2amx-attach-cli-list-messages-3j137-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `1a632a2` (spec 3j136). Scan baseline: `target/scratch/cand-3j136` (333 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/attach_cli/list_and_messages.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), the other test files, `tests/common/`.

Public test seams, unchanged: the `a2amx` binary (`new`, `attach`, `list`, `messages`, `cancel`), `Client`, `Request`, `Response`. Behavior-preserving test-support refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j136/findings.tsv`: two Large Method rows in `tests/attach_cli/list_and_messages.rs`: `attached_input_sets_hold_and_prefix_release_clears_it` (`:165`, 70 lines; the limit flags 70) and `messages_cli_prints_submitted_and_undeliverable_rows` (`:240`, 114 lines).

- `:165` checks two `list` outputs for the same session row: `cells[0]` is the id, `cells[1]` a valid name (not `-`), `cells[2..5]` is `generic off running`, `cells[8]` is `yes`, `cells[9]` is `0`, `cells[10]` is the hold cause, and `cells[6]` is the activity (`busy` then `working`). That is eight assertions written twice (`:193-200` and `:224-231`); only `cells[6]` and `cells[10]` differ.
- `:240` spells `Response::Accepted { id, recipient_hold, recipient_quota: None, owner_present: None }` three times, and the same literal once more in `cancel_is_silent_on_success_and_reports_errors` (`:380`, four in the file, none elsewhere in `attach_cli`). Each `SendMessage` request is built with four `.into()` conversions and awaited three times with the same shape.

Target shape, both private to `list_and_messages.rs`:

```rust
/// The reply to a message the daemon accepted: no quota notice, owner not reported; `recipient_hold` is the recipient's hold reason when it has one.
fn accepted(id: &str, recipient_hold: Option<&str>) -> Response

/// The session row `s1`'s fixed columns after `new --harness generic --deliver auto`: id, a valid name, `generic off running`, `yes` attached, zero queued, the given activity and hold cause.
fn assert_session_row(cells: &[&str], activity: &str, hold_cause: &str) -> anyhow::Result<()>
```

- `assert_session_row` checks `cells[0]`, `cells[1]` (not `-`, `validate_name`), `cells[2..5]`, `cells[6] == activity`, `cells[8]`, `cells[9]`, `cells[10] == hold_cause`. The details-only checks (`cells[11]` and `cells[12]` are the quota and size columns that plain `list` also prints, `cells[5]` and `cells[7]` durations, the trailing cwd and command line) stay in the first test. It takes `&cells` as `&[&str]`; `validate_name` already returns `anyhow::Result<()>`.
- `accepted` replaces the four literals. The test code binds `let accepted = sender.request(..)` in three places; rename those locals to `reply` (a local named `accepted` would shadow the function).
- The messages test is split by behavior, because its three rows are two behaviors that share nothing but the sender (a message to a live recipient shows as `submitted`; messages to an exited recipient show as `undeliverable` with `recipient_exited`) and the hand count with every other step is 87 lines, 18 over. The alignment of mixed widths is pinned by `tests/table.rs:53` `messages_table_aligns_columns_to_the_widest_cell`, so the CLI tests need only pin that the table is printed through `messages` with each row's cells. Each new test starts its own daemon and sender agent `agent-plan` (the `new_agent` call stays inline, its argument rows are out of scope):
  - `messages_cli_prints_a_submitted_row`: the live recipient `agent-review` (the `sh -c` child as now), the message `m_1`, the wait for `submitted`, then `messages` prints the header and the `m_1` row.
  - `messages_cli_prints_undeliverable_rows_with_the_recipient_exit_detail`: the held recipient `agent-hold`, its two messages (`Second`, and `Trailing ` with the trailing space, which pins that subjects print as stored), the kill, the waits for `undeliverable`, then `messages` prints the header and both rows. Session and message ids shift by one (no live recipient): the held agent is `s2`, the messages `m_1` and `m_2`.
  - Expected tables: each non-last column is padded to its widest cell (header included) plus two spaces; the last column (`SUBJECT`) is not padded (pinned at `tests/table.rs:53` and `:77`, produced by `format_table` in `src/table.rs`). Derived: first test header `"ID   FROM               TO                   STATE      DETAIL  SUBJECT\n"`, row `"m_1  agent-plan@host-a  agent-review@host-a  submitted  -       Parser issue\n"`; second test header `"ID   FROM               TO                 STATE          DETAIL            SUBJECT\n"`, rows `"m_1  agent-plan@host-a  agent-hold@host-a  undeliverable  recipient_exited  Second\n"` and `"m_2  agent-plan@host-a  agent-hold@host-a  undeliverable  recipient_exited  Trailing \n"`. The developer checks them against the real output and reports any difference as BLOCKED, never fixes an expectation by pasting the program's output.
  - Each test must end up at 69 lines or fewer; the hand count is about 50 and about 60.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows at `:165` (70 lines) and `:240` (114); limit flags 70 | `findings.tsv`, smallest Large Method row is 70 | probed |
| `Response::Accepted {` appears four times in `tests/attach_cli`, all in this file | `rg -c "Response::Accepted \{" tests/attach_cli` | probed |
| The 8 row assertions appear twice at `:193-200` and `:224-231`, differing only in `cells[6]` (`busy`/`working`) and `cells[10]` (`human_draft`/`-`); the first listing is `list --details`, the second plain `list`, and columns `[0..10]` sit in the same positions in both | read (consultant counted lines with awk) | read |
| `common::list_cells` returns the whitespace cells of the row; plain `list` has 13 columns (ending quota and size), `--details` adds the cwd and command after them | `tests/common/mod.rs:348-355`, `list_and_messages.rs:69-72` | read |
| Mixed-width alignment of the messages table is pinned in `tests/table.rs:53`; `messages` rows are in the order of the message ids | read | read |
| CodeScene counts non-blank lines from the signature to the closing brace: `:165` is 70, `:240` is 114 | awk count by the consultant matches `findings.tsv` | probed |
| With `accepted` and a three-message loop, `:240` is 87 lines (90 without the loop) | consultant hand count | read |
| `new_agent` returns `(session, token, addr)` | `main.rs` import, `tests/common/mod.rs:414` | read |

## 3. Out of scope

- The `new_agent` argument rows (a suite-wide agent-spec design, a later spec), `named_session_appears_in_the_list_table` and the other tests in the file.
- The other attach files' Large Methods.

## 4. Acceptance

- `cargo test --test attach_cli` passes; `-- --list` shows 65 tests (the baseline of 64, taken from a run and not from a count of attributes, plus the one the split adds), the old messages test name gone and the two new names present.
- Whole-tree scan, `scripts/codescene-count.sh compare target/scratch/cand-3j136 target/scratch/cand-3j137`: the two `list_and_messages.rs` Large Method rows gone; no row added anywhere (judged by file, line and category).
- `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression.
- Tester mutation pass: `assert_session_row` weakened per column (each of `[0]`, `[1]`, `[2..5]`, `[6]`, `[8]`, `[9]`, `[10]`); `accepted` changed (`recipient_hold` ignored, `recipient_quota` set); in the split tests, a wrong id or a swapped subject, and the trailing space of `Trailing ` dropped from the expected row; a helper mutant that ignores the `hold_cause` check must be killed (first call `human_draft`, second `-`).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | the `:240` target was unreachable: with `accepted` and a three-message loop the hand count was 87 lines (90 without the loop), 18 over; the named fallback was a single-caller helper that would have been cs-driven | architect split the test by behavior (a submitted row; undeliverable rows with the exit detail) after confirming `tests/table.rs:53` pins mixed-width alignment; the loop was dropped |
| draft review | consultant | a local `accepted` would shadow the new function (E0618) | spec requires renaming the locals to `reply` |
| draft review | consultant | claims row said `cells[11]` and `[12]` exist only for `--details`; plain `list` has 13 columns; line anchors off (`:196-203`/`:226-233` instead of `:193-200`/`:224-231`); the attribute count gave 63, the `--list` baseline is 64 | claims and anchors corrected; acceptance takes the baseline from a run |
| draft review | consultant | the mutation line "a mutant that makes the release not clear the hold must be killed through the helper's argument" cannot happen (the product mutant times out earlier) | reworded; see the architect row below |
| tester pass | architect (spec) | the architect's mutation list asked for "dropping an assertion" in `assert_session_row` and the line "must be killed" for the `hold_cause` check; a deleted assertion can only make a test pass, so no test can kill it | classified `unobservable` below; the spec's wording was the miss, not the tests |
| architect review | architect | no problems found in the diff; whole-tree scan 333 to 331 (both `list_and_messages.rs` Large Method rows cleared), nothing added | |

Times: not measured for this spec.

Mutants (tester, 19 run, 1 skipped, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged): killed: `generic off running` changed; `accepted()` ignoring `recipient_hold`, setting `recipient_quota`, setting `owner_present`; the submitted-row id, header and pad width; the trailing space of `Trailing ` (request and expected row separately); the expected `hold_session`; the cancel test's expected hold. Survived and classified: dropping `cells[0]` (equivalent: `list_cells` already selects the row by id), dropping `assert_ne!(cells[1], "-")` (equivalent: `validate_name` follows and rejects `-`), dropping `validate_name`, `cells[6]`, `cells[8]`, `cells[9]` or `cells[10]` checks (unobservable: deleting an assertion can only make a test pass; the tester called them gaps and the spec asked for them to be killed, which was wrong; the helper's body was read in the diff and holds every assertion), dropping the `m_2` `undeliverable` wait (equivalent: `fail_open` marks all of the recipient's messages in one transaction and the `m_1` wait observes it; five reruns passed). The product-side mutant (`recipient_exited` or the table padding) was skipped: it needs a rebuilt binary under no bounded guard; both strings are pinned by the two new tests and `tests/table.rs`.

CodeScene: `engineering` changes: one expected-reply constructor for four identical literals and one row check for two identical assertion blocks; the messages test split along the two behaviors it mixed (a live recipient's row; an exited recipient's rows), each now says in its name what it pins. Design read: no change exists only to clear a finding. Lost pin: the old test showed one table with three mixed-width rows; the alignment is pinned by `tests/table.rs:53` and `:77`.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
