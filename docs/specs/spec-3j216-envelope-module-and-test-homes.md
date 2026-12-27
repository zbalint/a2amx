# Spec 3j216: Slack envelope decoding in its own module, two test files tidied

## 0. Status

LOCKED.

**Scope:** `src/slack.rs`, `src/slack/watch.rs`, new `src/slack/envelope.rs`,
`tests/status/styling_and_edges.rs`, `tests/team/parse_sessions.rs`,
`tests/team/confine_config.rs`, new `tests/team/flag_sessions.rs`, `tests/team/main.rs`, and the
`slack` row of the module table in `AGENTS.md`, the Slack paragraph of `docs/architecture.md`
and the `parse_ts` row of `docs/verification-debt.md`. The architect makes the three document
edits at commit; the developer touches none of them (`AGENTS.md` also holds an unrelated
uncommitted edit of the owner's). No other file. Main checkout, branch `develop`, base `c40a4a7`. Seams: the test
targets `slack`, `status`, `team`. Context `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Three open CodeScene rows with a real design point. `src/slack/watch.rs` holds two
responsibilities: the Socket Mode connection lifecycle (connect, hello, reconnect, ACK) and the
decoding of a Slack envelope into a `gateway::Event` (filters, mention rule, timestamp,
unescaping), which needs no socket (E140). `tests/team/parse_sessions.rs` holds `team::parse`
session tests plus two confinement tests and one flag-grammar test that belong elsewhere
(E120). Two tests in `tests/status/styling_and_edges.rs` repeat one call per terminal size
(E17). A trial left E139 (`src/relay_files.rs`) open: clearing it needs a changed error message
or a new method that exists only to remove a four-line `match`.

## 2. `src/slack/envelope.rs` (new, private: `mod envelope;` in `src/slack.rs`)

2.0 The boundary: `watch.rs` keeps the envelope ID, the queue-before-ACK order and the ACK of
filtered events; the new module only turns a parsed value into an `Option<Event>` and touches no
socket.

2.1 Move `decode_envelope`, `channel_message`, `mentions_only_others`, `parse_ts` and
`unescape` from `src/slack/watch.rs`, bodies and comments unchanged, `channel_message` and the
helpers staying private. Only visibility changes: `decode_envelope` becomes `pub(super)`, which
makes `rustfmt` wrap its signature over five lines with a trailing comma (expected);
`mentions_only_others` drops `pub(crate)` (its one caller is `decode_envelope`).

2.2 `watch.rs` imports `super::envelope::decode_envelope`, keeps everything else, and drops the
imports only the moved code used (`valid_channel_id`, `valid_id`). The module gets a one-line
`//!` comment: decoding one Socket Mode `events_api` envelope into a `gateway::Event`, with the
message filters.

2.3 `AGENTS.md` `slack` row: the mention filter and the bot allowlist match move to
`slack/envelope.rs`; `slack/watch.rs` keeps the Socket Mode watch. The same move in the
`docs/architecture.md` Slack paragraph. The `parse_ts` debt row names `src/slack/envelope.rs`
and stays open (the 11/12-digit gap is unchanged).

## 3. `tests/status/styling_and_edges.rs`

`tiny_terminals_do_not_draw_a_bar`: one loop over `[(40, 2), (1, 24), (0, 0)]` with one
`assert_eq!` against the empty `Vec`, message `"{cols}x{rows}"`.
`separator_reserves_a_row_only_above_three_rows`: one loop over the three `(cols, rows,
expected bytes)` rows now written out, `(4, 2)` expecting an empty slice, same message. The
expected byte strings are unchanged. No other test changes.

## 4. `tests/team`

Move, body unchanged: `confinement_team_defaults_and_validation_are_explicit` and
`confined_claude_prompt_file_after_separator_is_ignored` to the end of
`tests/team/confine_config.rs`; `flag_sessions_support_bare_executables_and_first_equals_only`
to a new `tests/team/flag_sessions.rs` (`use super::*;`, and `mod flag_sessions;` in
`tests/team/main.rs`, alphabetical). Only imports the receiving files then need, and ones
`parse_sessions.rs` no longer needs, change.

## 5. Claims about existing code

| claim | where | how |
| --- | --- | --- |
| the five functions use nothing else from `watch.rs` | `src/slack/watch.rs:319` onward | probed (trial compiled; `slack` 97 passed) |
| no other caller of `mentions_only_others` or `decode_envelope` | `grep -rn` over `src`, `tests` | read; architect grep over `src` |
| the envelope filters are pinned through the watch | `tests/slack/watch/events.rs`, `tests/slack/watch_envelopes.rs`, `tests/slack/bots.rs` | read by the developer; mutants in §7 |
| no Semgrep rule or script names a moved function or `slack/watch.rs` | `.semgrep`, `scripts` | grep |
| `watch.rs` and the changed test files score 10.00 afterwards | `cs check` in the trial | probed by developer |

## 6. Out of scope

E139, E130, E131 (constructor signature changes are the owner's decision). No behaviour,
public item, error text or log line changes. No new tests.

## 7. Acceptance

- Before any edit: the pins named below are green, and `--list` of `slack`, `status` and `team`
  is captured.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass with 2390
  passed, 3 ignored. `--list` of `slack` and `status` unchanged; of `team`, the same count with
  only the module path of the three moved tests changed. Known flaky tests are in
  `docs/verification-debt.md`; rerun once and report.
- Show a comparison: bodies and comments of the five moved functions byte-identical; signatures
  checked separately (only the two visibility changes and the wrap of 2.1). The three moved
  tests byte-identical.
- `cs check` reports 10.00 for `src/slack/watch.rs`, `src/slack/envelope.rs` and each changed
  test file. The whole-tree count (`scripts/codescene-count.sh`, staged index against base) is
  the architect's and adds nothing.
- Mutants, scratch copy, each isolated (none re-executes the binary), bounded per `AGENTS.md`,
  running only the relevant target, each failing the named test:

  | mutant | fails |
  | --- | --- |
  | remove only the `user == own_user_id` rejection | a test at `tests/slack/bots.rs:175` |
  | remove the thread-reply filter | a test at `tests/slack/watch/events.rs:68` |
  | `mentions_only_others` always false | a test at `tests/slack/bots.rs:100` |
  | remove the whole `&amp;` branch | a test at `tests/slack/watch/events.rs:132` |
  | accept a bot absent from the allowlist | a test at `tests/slack/bots.rs:134` |
  | `rows < 2` in the `status::render` guard (`src/status/bar.rs:162`, not `clear_status`) | the two tests of §3 |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex GPT-6 (as it stated); developer Gemini
Helium (Medium), no advisor stated; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED
cycles: 0. CodeScene 102 to 99, no new finding (E17, E120, E140). The changes are engineering;
the consultant judged the module split so.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | byte-identity contradicted `rustfmt`: the wider visibility wraps one signature | bodies and signature checked separately |
| draft review | consultant | the scope excluded the architecture paragraph and the debt row the move makes stale | both added to scope |
| draft review | consultant | the mutant list named no pins or line anchors | table of mutant and failing test |
| tester pass | tester | the `parse_ts` debt row claimed `> 12` survives; a 12-digit test kills it (older error) | row corrected |
| tester pass | tester | zero columns with a full-height terminal is unpinned (older gap, confirmed by the architect) | debt row |
