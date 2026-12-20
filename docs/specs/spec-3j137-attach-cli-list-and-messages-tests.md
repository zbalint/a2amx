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
