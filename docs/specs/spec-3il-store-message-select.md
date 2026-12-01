# Spec 3il: one message column list and one `list` query in `store.rs`

## 0. Status

LOCKED after consultant review m_10303 (all findings applied; no second review: the rule that changed, the shape of `list`, was probed by the consultant). Context `a2amx-3il-store-message-select`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog classification batch E (consultant REPORT m_10166). A behaviour-preserving refactor of `src/store.rs`.

Scope (may edit): `src/store.rs` (`next_pending`, `get`, `list`, `message_from_row` neighbours, one new constant and one new helper), `docs/verification-debt.md`, and by Amendment 1 one new test in `tests/refs_and_list.rs` (or the daemon test file where `ListMessages` with a state is already tested).
Does not touch: `message_from_row` itself, the schema, `Store`'s async wrappers (their duplication is a recorded false-positive candidate, not this spec), `finish_attempt`/`reject_attempt` argument shapes (batch D), every other file, CHANGELOG, docs.

## 1. Why

The 13-column message projection (`seq, boot, sender_session, sender_address, recipient_session, recipient_address, subject, body, state, detail`, the `EXISTS` receipt subquery, `accepted_at, updated_at`) is spelled out four times: `next_pending` (`src/store.rs:~529`), `get` (`~755`) and twice in `list` (`~776`, `~793`), once per branch of `if let Some(session) = session`. `message_from_row` (`:914`) reads the columns by position, so a column added or reordered in one copy and not the others reads the wrong field with no compile error. The two `list` branches differ only in the `WHERE` clause and the bound parameters.

Target shape:
- `const MESSAGE_COLUMNS: &str = "seq, boot, ..., accepted_at, updated_at";` next to `message_from_row`, with a doc line saying `message_from_row` reads these by position, in this order.
- `fn select_messages(tail: &'static str) -> String { format!("SELECT {MESSAGE_COLUMNS} FROM messages {tail}") }` (the tail is always a literal in this file; nothing the caller supplied reaches it, and a doc line says so). `next_pending`, `get` and `list` use it.
- `list` keeps its two cases but as one statement and one row loop: `let tail = match session { Some(_) => "WHERE boot = ?1 AND recipient_session = ?2 AND (?3 IS NULL OR state = ?3) ORDER BY seq ASC", None => "WHERE (?3 IS NULL OR state = ?3) ORDER BY seq ASC" };` then `select_messages(tail)` and `query(params![boot, session, state])` in both cases (an unused `?1`/`?2` is fine: the bind count is the highest index, to be shown green). A single `WHERE (?2 IS NULL OR (boot = ?1 AND ...))` is rejected: the consultant's `EXPLAIN QUERY PLAN` shows it turns today's `SEARCH ... USING COVERING INDEX messages_recipient (boot=? AND recipient_session=?)` into a `SCAN`. Behaviour is exactly today's: with a session, rows of this boot to that recipient; **without a session, every row of every boot**. That is intended (the team-up note "messages lost in a daemon restart; see a2amx messages --state undeliverable" depends on it) and pinned by `tests/broker/limits_and_lifecycle.rs::graceful_restart_marks_exited_and_continues_ids` and `tests/broker/storage_and_retention.rs::migrates_v1_database_and_preserves_submitted_evidence`.

Rejected: a macro for the async wrappers (worse to read; false-positive candidate); a view or prepared statement shared across calls (a schema or lifetime change for no gain); changing `message_from_row` to read by column name (a behaviour-neutral but larger rewrite, own spec if wanted).

## 2. Pins and acceptance

Existing killers (read by the consultant): the read paths run through every daemon test that lists or gets messages (`tests/refs_and_list.rs`, `tests/teams/team_visibility.rs`, `tests/relay/outbound_and_reconnect.rs`, `tests/gateway.rs`); a wrong column order fails the first test that prints a subject or state. The all-boots behaviour and the `boot` filter are killed by the two tests named in section 1; `store.rs` has no unit-test module, so no new pin is needed for them. The developer names the test that kills "list with a session ignores `recipient_session`" (graceful_restart alone may not: its new boot holds only one message); if none exists, the tester classifies it and a gap row goes into `docs/verification-debt.md`. Capture a `CS_DISABLE_VERSION_CHECK=1 cs check src/store.rs` baseline before editing.

Mutants (tester, scratch): swap two names in `MESSAGE_COLUMNS`; drop the `EXISTS` receipt column; `list` adds `boot = ?1` to the no-session case; `list` drops the `state` filter; `list` with a session ignores `recipient_session`; `list` with a session drops `boot`; `get` or `next_pending` selects with a wrong tail. Each must fail a named test or be classified.

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; `rg "SELECT seq, boot" src` finds nothing; `rg -c "EXISTS \(SELECT 1 FROM attempts" src/store.rs` prints 1 (the `INSERT` at `:509` also lists `recipient_address, subject`, so that pattern is not used); whole-tree cs not above 812 and `src/store.rs` Code Duplication findings not above today's (the async-wrapper ones stay); design read by the consultant.

## 3. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| The projection is spelled out four times | `rg -n "SELECT seq, boot" src` -> `store.rs:529, 755, 776, 793` | probed |
| `list` has one production caller and passes `session: Option<&str>` from the wire | `src/daemon/views.rs:273` | read |
| Without a session the `WHERE` has no `boot` term | `src/store.rs:~793-801` | read |
| `message_from_row` reads by position, indices 0-12 in that order | `src/store.rs:914-933` | read (consultant) |
| The all-boots behaviour is pinned | `tests/broker/limits_and_lifecycle.rs:598-683`, `tests/broker/storage_and_retention.rs:170` | read (consultant) |
| The merged OR-guard WHERE loses the index; per-branch tails keep it | `EXPLAIN QUERY PLAN` on `messages_recipient` (`store.rs:438`) | probed (consultant) |

## 4. Out of scope

`message_from_row`, the async wrappers, attempt-outcome handling (batch D), the schema, any change of what `list` returns.

## 5. Amendments

1. (Tester pass m_10313: mutant M4b survived.) Replacing the state filter of the no-session tail by an always-true term passes the whole suite: no test lists with `session: None` and `state: Some(..)`. That is the production path of `a2amx messages --state undeliverable` and of the team-up "messages lost in a restart" note, a message-listing path, so a gap there needs the owner's approval to stay open; it is closed instead. New pin, a contract test shown PASSING on the current code, in `tests/refs_and_list.rs` (or next to an existing `ListMessages` state test if the developer finds one): a daemon holding messages in at least two different states (for example one `pending`/`submitted` and one `undeliverable`, produced the way the neighbouring tests produce them) answers `ListMessages { session: None, state: Some("<state>") }` with only the rows of that state, and `state: None` with all of them. Named for what it pins, e.g. `list_without_a_session_filters_by_state`. Mutants for the tester's confirmation: the no-session tail with the state term always true (M4b), and with it always false. Recorded as equivalent: `LIMIT 1` dropped in `next_pending` (the caller reads one row). Noted: `next_pending` ORDER BY ASC to DESC is killed by `delivery::tests::recheck_fails_human_head_and_delivers_the_next_agent_message` (the integration test `two_messages_submit_in_acceptance_order` passed 3 of 3 under that mutant, so the lib test is the real pin).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer (senior) Gemini 4 Hydrogen Medium for planning, working and advisor; tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 0; one architect amendment after the tester pass (amendment 1).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | the draft's single `WHERE (?2 IS NULL OR (boot = ?1 AND ...))` turns the `messages_recipient` index search into a table scan (EXPLAIN QUERY PLAN probe); the architect had claimed "exactly today's behaviour" from the rows alone | per-branch tails with the same bound parameters |
| draft review | consultant | acceptance `rg "recipient_address, subject"` also matches the `INSERT` column list and could not pass | replaced by a count of the receipt subquery |
| draft review | consultant | claims 4-5 were open: the all-boots behaviour is intended and already pinned by two broker tests; the "store unit test" seam does not exist | claims filled, the owner question closed |
| tester pass | tester (deepseek) | the no-session state filter replaced by an always-true term survived all tests (message-listing path, `a2amx messages --state undeliverable`) | amendment 1: new test `list_without_a_session_filters_by_state`; the tester confirmed it kills the always-true, always-false and inverted mutants and is sensitive to its own cancel step |
| tester pass | tester | `LIMIT 1` dropped in `next_pending` is equivalent (the caller reads one row) | recorded in amendment 1, no debt row |
| design read | consultant | the `?3` in the no-session tail and the `select_messages` comment needed a why (rusqlite checks the bind count against the highest index; tail is spliced into SQL text) | two comments edited by the architect after the checks (comment-only, fmt and clippy rerun) |
| design read | consultant | optional: one more `\` continuation in the const, one `let ... else` style for the second send in the new test, helper name `listed_subjects`; the new test sits in `refs_and_list.rs` (CLI-oriented) rather than a broker file | left; scope named the file |

Change tags: `MESSAGE_COLUMNS`, `select_messages`, the single `list` statement, the new test: engineering. No cs-driven change. Tester: 13 mutants plus the amendment confirmation, all killed except the one closed by amendment 1 and one equivalent. Whole-tree cs 812 -> 810; `src/store.rs` 8.41 -> 8.67 (11 -> 9 findings: `next_pending` and `get` duplication gone; the async-wrapper duplication stays as a false-positive candidate). Process note: `tester` mutant 2 hung the broker target past the 900 s job deadline because failing message reads leave delivery waits spinning (named failures were assertion failures).
