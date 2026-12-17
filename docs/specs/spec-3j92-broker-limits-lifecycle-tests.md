# Spec 3j92: broker limits and lifecycle tests, struct-update limits, shared session and message fixtures

## 0. Status

LOCKED. Context `a2amx-broker-limits-lifecycle-tests-3j92-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `0a2e4f4`.

Scope (may edit): `tests/broker/limits_and_lifecycle.rs` only. Does not touch: any `src/` file, `tests/common/`, `tests/broker/main.rs` and the sibling broker test files (other files repeat `ListMessages` and `NewSession` literals; a follow-up may move the new fixtures to `main.rs`), docs other than this spec's review record and the verification ledger.

## 1. Why

CodeScene reports on `tests/broker/limits_and_lifecycle.rs` (691 lines, 10 tests; `target/scratch/base-3j91/findings.tsv`): Large Method at L4 (71 lines), L458 (99) and L604 (86), Bumpy Road Ahead at L259, Code Duplication at L321 and L390, Low Cohesion and Overall Function Size. The causes, read in the file: each of the 3 `Limits { .. }` literals spells 11 fields although exactly three differ from `Limits::default()` (`src/messaging.rs` L169-184; the other eight equal the default: 20, 30, 6, 60, 7 days, 24 h, 10 min, 60 s); `session(&mut admin, dir, Some(name), Harness::Generic, Deliver::Hold)` appears 24 times although `main.rs` has had `hold_session(admin, dir, name)` since spec 3j89; `accepted(send(..), "m_N", Some("deliver_hold"))` with body `"body"` appears 11 times; the `match admin.request(Request::ListMessages { .. })` unwrap block appears 6 times; two tests spell out a 16-field `NewSession` literal that `common::new_session(name, argv)` builds (`cols: 40, rows: 10`, `Harness::Generic`, `Deliver::Hold`, everything else empty).

Alternatives rejected: a macro for the three-session setup (hides what a test arranges); moving the fixtures into `main.rs` now (scope); a `spawn_exit_recipient` helper (the cancel test does not need an exiting recipient, so the helper would have two callers each discarding half its result); a fixture for the repeated stored/rate setup beyond `start_with_limits` (the two tests are parallel on purpose; their duplication is dispositioned from the run, not contorted).

## 2. Target shape (the consultant attacked it; decisions folded)

File-local imports: the file adds its own `use` lines for `tempfile::TempDir`, `a2amx::daemon::Daemon` and `a2amx::wire::MessageInfo` (none are in `main.rs`'s imports; the consultant read them). Fixtures:

- `async fn start_with_limits(limits: Limits) -> (TempDir, Daemon, Client)`: tempdir, `common::start_daemon_in(dir.path(), Some("host-a"), limits)`, admin client connect. Mirrors `common::start_daemon`. Three callers: the three limit tests. The two restart tests and `not_ready_and_queued_hold_reasons` keep their own `start_daemon_in(.., Limits::default())` lines (a restart reuses one directory).
- Limits are struct updates over `Limits::default()` with exactly the base's non-default fields:
  - `pending_limit_and_content_errors`: `Limits { max_pending_per_recipient: 2, rate_per_minute: 100, max_stored_messages: 100, ..Limits::default() }`
  - `stored_limit_and_rate_limit_are_independent`: `Limits { max_pending_per_recipient: 100, rate_per_minute: 100, max_stored_messages: 2, ..Limits::default() }`
  - `rate_limit_does_not_cross_sender_sessions`: `Limits { max_pending_per_recipient: 100, rate_per_minute: 2, max_stored_messages: 100, ..Limits::default() }`
  Every value is kept (including `max_stored_messages: 100`, which no assertion in the first test can see).
- Sessions: each of the 24 `session(.., Harness::Generic, Deliver::Hold)` calls becomes `hold_session(&mut admin, dir.path(), Some(name))`; unused tuple parts bind as `_` (`let (_, _, mut sender) = ..`, one line in rustfmt); the Claude/Auto recipient in `not_ready_and_queued_hold_reasons` keeps `session`. The two `harness: Harness::Generic,` fields are not session calls.
- `async fn list_messages(admin: &mut Client, session: Option<String>, state: Option<&str>) -> Vec<MessageInfo>`: the `ListMessages` request and the `Messages` match with the `unexpected response` panic (6 uses, including the pending-count loop of `limit_edge_default_rate_accepts_twenty_sends`, which clears its Bumpy Road).
- `async fn send_held(sender: &mut Client, to: &str, subject: &str, id: &str)`: `accepted(send(sender, to, subject, "body").await, id, Some("deliver_hold"))` (11 uses, all body `"body"`).
- `NewSession` literals become `NewSession { env: .., deliver: .., ..common::new_session(Some("recipient"), &["sh", "-c", SCRIPT]) }` with no comma after the base expression (a comma does not compile). The exact-body test keeps `deliver: Some(Deliver::Auto)` and `env: [("OUT", ..)]`; the script becomes a `const RAW_INPUT_SCRIPT: &str` holding exactly `stty raw -echo; printf '\\033[?2004h'; cat > \"$OUT\"` (the string as written in the base source, escapes included) under its comment "Raw input avoids the terminal's canonical line-length limit." The exit test uses `const EXIT_LOOP_SCRIPT: &str` exactly `while [ ! -f \"$EXIT\" ]; do sleep 0.01; done`, `env: [("EXIT", ..)]`, deliver default (`Hold`).
- Splits (no helper for the recipient):
  - `recipient_exit_cancelling_and_filtering` (99 lines) becomes `cancelling_a_pending_message_twice_fails_and_filters_it_out` and `recipient_exit_makes_pending_undeliverable_and_refuses_sends`. The cancel test uses `hold_session` for its recipient (a deliberate arrangement change: the recipient no longer runs the exit loop; `new_agent` already waits until the session is running, so the `wait_agents` check is not needed there; no assertion changes); it sends `m_1`, `m_2`, cancels `m_1` (`Response::Ok`), cancels again (error text contains `cancelled`), then `list_messages(.., Some(recipient_id), Some("pending"))` holds only `m_2` addressed to `recipient@host-a`. The exit test inlines the struct-update `NewSession`, asserts `Response::Created { .. }` (it no longer needs the id), waits with `wait_agents` for `recipient@host-a` running, sends `m_1`, `m_2`, writes the exit marker, waits `m_2` `undeliverable` with detail `recipient_exited` and asserts a third send fails `recipient_exited`.
  - `graceful_restart_marks_exited_and_continues_ids` (86 lines) becomes `graceful_restart_marks_pending_messages_daemon_stopped` (after the restart, `m_1` is `undeliverable` with detail `daemon_stopped`, `m_1` is in the unfiltered list, and a new sender gets `unknown_message` for `m_1`) and `message_ids_continue_after_a_graceful_restart` (after the restart a new sender sends to a new recipient and gets `m_2`; the new recipient's list holds only `m_2`). The shared first half is `async fn restart_with_one_pending(dir: &Path) -> (Daemon, Client)`: first daemon, sender and recipient sessions, `m_1` held, shutdown, second daemon, new admin client. Two callers. Each split binds the new sender (and the second also the new recipient) itself.
- All tests keep the order: daemon, admin, sessions, sends, assertions, `daemon.shutdown()`. A failing assertion leaves a dropped `Daemon` as in the base.

Behaviour preserved: every assertion, literal and id; the only arrangement change is the cancel test's recipient. Eight tests keep their names (`pending_limit_and_content_errors`, `limit_edge_exact_body_is_delivered_and_submitted`, `limit_edge_oversized_body_is_refused_without_queueing`, `limit_edge_default_queue_accepts_fifty_open_messages`, `limit_edge_default_rate_accepts_twenty_sends`, `stored_limit_and_rate_limit_are_independent`, `rate_limit_does_not_cross_sender_sessions`, `not_ready_and_queued_hold_reasons`); two are replaced by four.

## 3. Out of scope

`main.rs`, `tests/common`, sibling broker test files, `src/`; Low Cohesion, Code Duplication L321/L390 and Overall Function Size if they remain (dispositioned on merit with evidence; a remaining duplicated pair is recorded, not contorted).

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test broker -- --list`: the base names minus the two split tests plus the four named above; no other change; `cargo test --test broker limits_and_lifecycle` passes.
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j91 CAND`: the three Large Methods and the Bumpy Road cleared; Code Duplication L321/L390, Low Cohesion and Overall Function Size cleared or dispositioned with numbers; none added.
- Full `cargo test` once. Tester mutation check (isolated, scratch snapshot, AGENTS.md bounds; inherited `ulimit -u`, `timeout`, `pgrep -c -x a2amx` guard): `src` limits (`max_pending_per_recipient` off by one, `rate_per_minute` window, `max_stored_messages` check, `recipient_exited`, `daemon_stopped` detail, message id continuation after restart, cancel-twice error text), fixtures (`send_held` id, `list_messages` state filter and session, exit-test marker and env, limits override values, the `new_session` env, `start_with_limits` host name), and what the spec does not say. Known: dropping `max_stored_messages: 100` in the first test is unobservable; a mutant that removes the exit test's `env` override loops forever until `wait_status` times out (10 s), so give it a timeout budget; a mutant on `cat > ""` in the exact-body test fails fast.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 691 lines, 10 tests, findings at L4, L259, L321, L390, L458, L604 | file, `base-3j91/findings.tsv` | read, `rg -c '#\[tokio::test\]'` |
| `Harness::Generic,` 26 matches: 24 session calls, 2 `harness:` fields (L106, L485) | file | probed, consultant read |
| `ListMessages` 6, `Limits {` 3, `Some("deliver_hold")` 11 (all body "body") | file | probed |
| exactly three fields differ from default per literal: pending 100 or 2 vs 50, rate 100/2 vs 20, stored 100/2 vs 10 000 | file L8-18, L322-336, L394-408; `src/messaging.rs` L169-184 | read |
| `hold_session(admin, dir, name: Option<&str>) -> (String, String, Client)` | `tests/broker/main.rs` L69 | read |
| `common::new_session(Option<&str>, &[&str]) -> NewSession`: cols 40, rows 10, Generic, Hold, rest empty | `tests/common/mod.rs` L28-47 | read |
| `main.rs` imports no `TempDir`, `Daemon`, `MessageInfo` | `tests/broker/main.rs` L6-17 | read |
| `new_agent` waits until the session is running (token file) | `tests/common/mod.rs` | consultant read; developer confirms by running the cancel test |
| ListMessages also repeats in other broker files (12 in the directory) | `rg` | probed |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/broker/limits_and_lifecycle.rs` (691 to 411 lines, 8 findings) lost 6: three Large Methods, Bumpy Road Ahead, Low Cohesion and Overall Function Size; CodeScene 503 to 497, none added. Two Code Duplication findings remain on `stored_limit_and_rate_limit_are_independent` and `rate_limit_does_not_cross_sender_sessions`: the tests are parallel on purpose (three hold sessions and two `send_held` calls, then one limit assertion each); sharing that setup would hide what each pins, so it is left for the owner's review as a possible false positive, not cleared. Fixtures `start_with_limits`, `list_messages`, `send_held`, `restart_with_one_pending`, two script consts, `Limits` struct updates, `common::new_session` struct updates; two tests split into four. 80 tests in the broker binary.

Time: developer about 12 min; tester about 20 min (22 mutants, six base reruns).

Mutants: developer 6 killed, 1 equivalent survivor; tester 18 killed, 5 survivors (22 mutants); architect 1 (`stty raw -echo;` dropped from `RAW_INPUT_SCRIPT`): killed by `limit_edge_exact_body_is_delivered_and_submitted`. Survivors, besides the `0..=max` mutant below: the cancel-twice error text (equivalent: the state prints as `cancelled`), `AUTOINCREMENT` removal (unobservable in the restart scenario), `max_stored_messages: 100` removed from the first test (unobservable: `queue_full` comes from the pending limit; the base passes too), and the rate window 60 to 61 seconds (no seam: the window ages in wall-clock time; same on the base; message-admission path, ledger row in `docs/verification-debt.md`). The tester's `0..=max` mutant in `next_eligible_human` is human-bound delivery code these tests do not reach; it was not a mutant of this diff's scope.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: three `Limits` fields are non-default per literal (`max_stored_messages` 100, `max_pending_per_recipient` 100); the draft's example would have raised a stored limit to 10 000 unseen | all three literals spelled out in the spec (architect miss) |
| Draft review | consultant | counts wrong: 10 tests not 9, four new tests, 24 session calls not 26 | corrected (architect miss) |
| Draft review | consultant | `spawn_exit_recipient` had two callers each discarding half its result | helper dropped; cancel test uses `hold_session`, exit test inlines (architect miss) |
| Draft review | consultant | imports for `TempDir`, `Daemon`, `MessageInfo` missing; comma after base struct does not compile; `_` bindings decide line counts; `start_with_limits` fits three callers | all folded into section 2 (architect miss) |
| Tester pass | tester | first mutation attempt inherited `CARGO_TARGET_DIR` of another task; results discarded and rerun | corrected runner; no change to the diff |

Change tags: all fixtures and splits: engineering (each removes text repeated 3 to 24 times or gives a long test one behaviour). No cs-driven change.
