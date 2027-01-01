# Spec 3j261: the store's queries take typed recipients and scopes

## 0. Status

LOCKED.

**Scope.** Edit `src/store.rs`, `src/store/tests.rs`, `src/delivery.rs`,
`src/daemon/admission.rs`, `src/daemon/lifecycle.rs`, `src/daemon/notices.rs`,
`src/daemon/views.rs`. Does not touch `tests/`, `docs/`, `Cargo.toml`, the database schema,
the wire protocol or any other file. Main checkout, branch `develop`, context
`a2amx-3j261-store-scopes`. Test seam: the unit tests in `src/store/tests.rs`, the simplest
place to hold open messages of two boots at once.

## 1. Why

`Store` takes `boot` and `session` as two loose strings in six methods, and two of them use
`Option<&str>` for the session with opposite meanings: `fail_open(boot, None, ..)` fails every
open message of one boot, while `list(boot, None, ..)` returns every message of every boot and
ignores `boot`. Nothing in the signatures says so. CodeScene reports the facade methods as
duplicated (`src/store.rs` score 9.09, six findings).

Rejected: a macro or generic job helper around `self.run` (hides the closure capture, keeps the
loose strings); splitting `store.rs` (the ambiguity stays).

## 2. `src/store.rs`

Add above `Store`, each `pub(crate)` with `#[derive(Debug, Clone)]` and a one-line doc comment:

```rust
/// One session within one daemon run.
pub(crate) struct BootSession { pub(crate) boot: String, pub(crate) session: String }
impl BootSession { pub(crate) fn new(boot: &str, session: &str) -> Self }

/// Which open messages fail together.
pub(crate) enum FailScope { Boot(String), Recipient(BootSession) }

/// Which messages a listing covers.
pub(crate) enum ListScope { AllHistory, Recipient(BootSession) }
```

Facade methods and the private SQL function of the same name:

| Method | New parameters after `&self` |
| --- | --- |
| `next_pending` | `recipient: BootSession` |
| `fail_open` | `scope: FailScope, detail: &str` |
| `list` | `scope: ListScope, state: Option<MessageState>` |
| `open_system_message` | `recipient: BootSession, subject: &str` |
| `last_message_age` | `participant: BootSession` (it matches the session as sender or recipient) |
| `has_earlier_open` | `recipient: BootSession, seq: i64` |

The private functions take `BootSession`, `FailScope` and `ListScope` by reference, `detail` and
`subject` as `&str`, and `state` and `seq` by value. `list` keeps one row-decoding loop, with the
SQL tail and its parameters chosen by the scope. `open_counts(boot)` does not change.

Every SQL statement stays byte for byte the same, except the all-history tail of `list`. It now
binds one parameter: `WHERE (?1 IS NULL OR state = ?1) ORDER BY seq ASC` with `params![state]`.
The comment there about the bind count is removed with it. In `fail_open`, drop the unused
`changed` binding while rewriting the `match`.

## 3. Callers

Change only what is needed to build the new arguments (imports, the values and, in
`next_deliverable`, one local):

- `src/daemon/admission.rs` (`next_pending` for the human session).
- `src/daemon/lifecycle.rs`: `FailScope::Boot(self.runtime.boot.clone())`, `"daemon_stopped"`.
- `src/delivery.rs`: `FailScope::Recipient(..)` with `"recipient_exited"`; `next_deliverable`
  builds one `BootSession` after the `Hold` check and passes `recipient.clone()` to
  `next_pending` and `recipient` to `has_earlier_open`.
- `src/daemon/notices.rs` (`open_system_message`, `last_message_age`).
- `src/daemon/views.rs`: the `list` request maps `session: Option<String>` to
  `ListScope::Recipient` for `Some` and `ListScope::AllHistory` for `None`; `has_earlier_open`.

- `src/store/tests.rs`: the existing call in `an_operation_after_close_reports_a_closed_store`.

## 4. Pins, written first

In `src/store/tests.rs`, written against the current signatures and passing on the current code
(contract tests), then rewritten to the new call expressions with every expected value
unchanged. Rows are literal, in two boots (`boot-a`, `boot-b`) that share a session id unless
a pin says otherwise. Boot and session fixture values differ visibly, so a swapped pair cannot
match. Separate named tests; one shared insert helper is fine.

1. `list`: without a session, the rows of both boots; with a session, only that boot and
   session. Rows include pending and cancelled ones, and a row with the matching state in each
   excluded group (other boot, other session of the same boot). Both forms also with a state
   filter. Assert the ordered sequence numbers.
2. `fail_open` for a boot fails the open rows of every session of that boot, including one
   `delivering` (via `begin_attempt`). Assert state and detail of each row with `get`; the other
   boot's rows and a closed row are unchanged.
3. `fail_open` for a recipient: the same, for that recipient's rows only, including a
   `delivering` one; the other boot's same session id and the same boot's other session stay
   open. This closes the per-session `fail_open` row of `docs/verification-debt.md`; the
   architect removes that row in the accepting commit.
4. `next_pending`: the other boot's pending row is inserted first, and the call returns the own
   row's sequence number.
5. `has_earlier_open`: false for the own head when the only earlier open row is the other
   boot's; positive control with a later cutoff that is true.
6. `open_system_message`: the other boot holds a row from sender `daemon` with the exact
   subject, the queried boot one with a different subject; false there, true for the other boot.
7. `last_message_age`: use a session id that appears in `boot-a` neither as sender nor as
   recipient. `None` for `boot-a`; `Some` in `boot-b` once for a sender-only row and once for a
   recipient-only row.

## 5. Out of scope

`open_counts`, `insert_message` and `NewMessage`, the message state strings, `is_open_sql!`, any
move of code out of `store.rs`, any change in `tests/`.

## 6. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass
  (`unset CARGO_TARGET_DIR` first).
- `git diff` shows no SQL text change other than the all-history tail.
- `CS_DISABLE_VERSION_CHECK=1 cs check --file-name src/store.rs < src/store.rs` reports no
  finding; `store.rs` stays below 1,000 lines (966 now).
- The architect, after staging: `scripts/codescene-count.sh scan --out DIR --index` compared
  (`compare BASE_DIR CANDIDATE_DIR`) with a scan of the base commit shows no added finding and
  the six `src/store.rs` findings gone. The probe covered the facade only; a finding that
  remains goes to the architect as a design question, not into a workaround.
- Mutation pass by the tester, in scratch copies only, all isolated (none touches a path that
  re-executes the binary), each killed by a wrong row or state, not by an SQL error:
  - replace each of the seven `boot = ?N` conditions of the changed queries (not `insert_message` or `open_counts`) with `?N IS NOT NULL` at the same index;
  - widen the recipient listing to all history;
  - widen a recipient failure to its whole boot;
  - restrict the recipient failure to `pending` rows;
  - make `views.rs` always send `AllHistory`
    (`message_ids_continue_after_a_graceful_restart` is expected to fail).

## Claims about existing code

| Claim | Evidence | How |
| --- | --- | --- |
| `list` with no session ignores `boot` | `src/store.rs:782-805` | read |
| `fail_open` with no session is boot-wide | `src/store.rs:712-743` | read |
| The six private functions have no caller but their facade method | `rg` over `src/store.rs` | read |
| `views.rs` is the only caller of `list` | `rg` over `src` and `tests` | read |
| A listing with and without a session is pinned across a restart | `tests/broker/limits_and_lifecycle.rs:396-427` | read |
| The facade change alone clears all six findings (score 10.00) | scratch copy of `store.rs`, facade and types only, `cs check` | probed |

## Amendment 1: the scope types live in `src/store/scope.rs`

Section 2 placed the types in `src/store.rs`. With them there CodeScene reports a new
`Low Cohesion` finding on that file (8.81); the facade-only probe had not shown it. Move
`BootSession`, its `new`, `FailScope` and `ListScope`, unchanged, to the new file
`src/store/scope.rs`, and in `src/store.rs` declare `mod scope;` and
`pub(crate) use scope::{BootSession, FailScope, ListScope};`. No caller changes.

The module has one job: naming which messages a query covers. It is added to the edit scope of
section 0. A scratch copy of that shape scores 10.00 for both files (probed on the developer's
diff). The change is prompted by the finding; the alternative that also clears it, callers
writing the struct literal without `new`, reads worse.

Acceptance addition: `cs check` reports no finding for `src/store/scope.rs` either, and it is
staged before the `--index` scan so that the scan sees it.

## Amendment 2: pins for the predicates the mutation pass found unpinned

The required mutants were all killed. Five further mutants survived the store tests, each a gap in
committed SQL that this change rebinds. Add named tests to `src/store/tests.rs`; no production
change. Edit scope: that file only.

1. `next_pending` and `has_earlier_open` take only the named recipient's rows. In one boot, insert
   a row for `session-2`, then two rows for `session-1`. `next_pending` for `session-1` returns the
   first of its two rows (not `session-2`'s, not the later one), and `has_earlier_open` for
   `session-1` at that seq is false.
2. `open_system_message` counts only an open notice from the daemon to that session. With subject
   `Heartbeat` in one boot, insert: a row from a sender other than `daemon` to `session-1`, a row
   from `daemon` to `session-2`, and a row from `daemon` to `session-1` that is then cancelled. The
   answer for `session-1` is false.
3. `fail_open` leaves finished rows alone, in both scopes. A row for `session-1` finished as
   `Submitted` and one finished as `Unsubmitted` (through `begin_attempt` and `finish_attempt`)
   keep their state after `fail_open(Recipient(..))` and after `fail_open(Boot(..))`.

Acceptance: `cargo test --lib store::tests`, `cargo clippy --all-targets -- -D warnings`,
`cargo fmt --check`; `cs check` reports no finding for `src/store/tests.rs`; no existing test or
assertion changes. These tests pass on the current code. Each must fail on the mutant it is for:
X5/X6 (the `recipient_session` condition of `next_pending` / `has_earlier_open` made always true),
X2 (the `sender_session` condition made always true), X3 (the open-state condition of
`open_system_message` made always true), X4 (the open-state condition of the recipient
`fail_open` replaced by `state != 'cancelled'`), and the same replacement in the boot arm.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex; developer Gemini Helium (Medium), one
model for planning, working and advisor; tester `deepseek-v4.1-flash` (high) on OMP, advisor
model not stated. BLOCKED cycles: 0. Amendments: 2.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Codex) | The draft said the store tests were the only place with two-boot rows; a delivery test also opens a store | Claim corrected before lock |
| Draft review | consultant (Codex) | The draft missed an existing caller in the closed-store test | Added to scope before lock |
| Implementation | developer (Gemini) | `Low Cohesion` appeared on `src/store.rs`; the architect's probe had changed only the facade, predicted 10.00 and so missed it | Amendment 1: scope types in `src/store/scope.rs` (`cs-driven`, reads as well or better) |
| Architect review | architect (Claude) | The new pins added a five-argument helper and a 73-line test | Fixed by the developer; the follow-up duplication led to two test fixtures (`engineering`) |
| Tester pass | tester (DeepSeek) | Five mutants beyond the required list survived: other recipients in `next_pending` and `has_earlier_open`, sender and open state in `open_system_message`, closed states in recipient `fail_open` | Amendment 2: three named tests; the architect reran all five plus the boot arm and two required mutants, all killed |
| Architect review | architect (Claude) | The architect deleted the tester's plan with the scratch directory before reading it | Not recoverable; the report's mutant list and commands were used |

Accepted as is: `other_boot_earlier_fixture` returns a four-element tuple. It is a test fixture
with two short callers, and a named struct would add more than it explains. No consultant design
read of the `cs-driven` tag was done.

Added after the push: the consultant read `src/store/scope.rs` retrospectively and confirmed the
tag (`cs-driven`, reads as well or better); they would accept the module without the finding, as
the one place that shows how failing and listing widen differently.

Result: `codescene-count.sh` compare of the staged tree against `b51f1a2` goes from 84 to 78
findings, the six duplication findings of `src/store.rs`, none added.
