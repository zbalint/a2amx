# Spec 3io: split `delivery::run` into one pass per message

## 0. Status

LOCKED after consultant review m_10410 (all findings applied; no second review, no rule changed). Context `a2amx-3io-delivery-run`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog batch D, second half (the first half was spec 3in). A behaviour-preserving refactor plus one pin on a path no test covers.

Scope (may edit): `src/delivery.rs` (`run` and the new functions below; the new pin goes in its `mod tests`, and one assert may be added to the existing recheck test, section 3), `docs/verification-debt.md` only if a row is needed.
Does not touch: the `Channel` and `Ticket` traits and their three implementations, `AttemptOutcome`, `Store`, `RecheckFn`, `hold_name`, `codex::run`, any other file, CHANGELOG, docs.

## 1. Why

`delivery::run` (`src/delivery.rs:398`) is one loop whose body is an inline `async` block with six early `return Ok(true)` (lines 415, 418, 426, 437, 440, 443), a trailing `Ok(true)` at 454 and one `return Ok(false)` (line 411). `cs check` reports a Complex Method (cc 13) and a Bumpy Road (2 bumps) there. Two things make it hard to read for someone who has not seen it: the block's `Result<bool>` where `true` means "keep looping" and `false` means "the channel exited, stop", and two jobs in one body: decide which message may be delivered now, and deliver it. The recheck of a human-sent head belongs to the second: it is the last check before the envelope is handed over, it needs the head by value, and it ends the pass the same way a delivery does.

Target shape (the developer may change names, not the responsibilities or the order of side effects in section 2):

- `run` keeps only the loop: arm the two wake-up futures (before `deliver_next`: `wake` is fed by `notify_waiters`, so a wake-up that arrives during a pass is lost if the arming moves after it), call `deliver_next`, act on its result (`Break` returns, `Err` logs `message delivery storage failed` and the loop goes on), then the `select!` wait. The error log text and the one-second interval stay.
- `async fn deliver_next<C: Channel>(channel: &C, store: &Store, boot: &str, recheck: &RecheckFn) -> anyhow::Result<ControlFlow<()>>`: one pass. An exited channel fails its open messages (`recipient_exited`) and returns `Break(())`; otherwise it asks `next_deliverable` for a head, delivers it with `deliver_head`, and returns `Continue(())`. `std::ops::ControlFlow` replaces the `Result<bool>` convention; no new enum.
- `async fn next_deliverable<C: Channel>(channel: &C, store: &Store, boot: &str) -> anyhow::Result<Option<Message>>`: the head message that may be delivered now, or `None`. It runs `channel.prepare()`, stops on `Deliver::Hold`, takes `store.next_pending`, and refuses a head while an earlier message of the same recipient is still open (the existing "uncertain side effect" guard, comment kept).
- `async fn deliver_head<C: Channel>(channel: &C, store: &Store, head: Message, recheck: &RecheckFn) -> anyhow::Result<()>`: for a human-sent head the recheck may fail it (`begin_attempt`, `finish_attempt` with `AttemptOutcome::Failed`, then `message_notify`); otherwise it takes the channel's ticket, `begin_attempt`, submits the envelope, maps `DeliveryOutcome` to `AttemptOutcome`, `finish_attempt`, then `message_notify`.

Rejected: a state struct holding `channel`, `store`, `boot` and `recheck` (four values that already travel as parameters of three small functions; a bag would only rename them); a separate function for the recheck branch (one caller, a few lines inside `deliver_head`); a `Pass { Continue, Stop }` enum (`ControlFlow` already says it); changing `Result<bool>` into a `bool` field of `AttemptOutcome` or any store change (out of scope). Splitting only to bring cc under a threshold is not the aim: if `deliver_head` or `deliver_next` still reads as two jobs, the design is wrong, not the metric.

## 2. Order of effects (must not change)

`channel.exited()` → (exited: `fail_open`, stop) → `channel.prepare()` → `channel.deliver() == Hold` → `store.next_pending` → `store.has_earlier_open` → (human sender and `recheck` returns a reason: `begin_attempt`; only when it returns `Some`, `finish_attempt(Failed)` and `message_notify`; end the pass either way) → `channel.begin()` → `store.begin_attempt` → `ticket.submit` → `store.finish_attempt` → `message_notify`. The two wake-up futures are armed before the pass starts. Every early exit that returned `Ok(true)` keeps the loop going; a storage error ends the pass, is logged, and the loop goes on to its wait. A pass that is rejected at any step leaves no state behind except what the steps before it already wrote.

## 3. Pins

Existing killers (read, `src/delivery.rs` tests): `delivers_the_head_message_through_the_channel`, `delivers_a_daemon_message_with_the_system_header`, `a_channel_that_cannot_begin_leaves_the_message_pending`, `hold_delivery_never_begins`, `an_exited_channel_fails_open_messages`, `recheck_fails_human_head_and_delivers_the_next_agent_message`. The unit tests' `FakeTicket` always returns `Submitted`, so the `DeliveryOutcome` mapping is killed only by the integration tests in `tests/delivery.rs` (unsubmitted at lines 342, 542, 944; undeliverable at 449, 577).

One new pin, shown PASSING on the current code (a contract test, no red phase): `a_later_message_waits_while_an_earlier_one_is_still_delivering`. Fixture: `fixture()` makes the first message; add a second for the same session as `recheck_fails_human_head_and_delivers_the_next_agent_message` does; `store.begin_attempt` on the first leaves it `delivering` and unresolved (the head is then the second, because `next_pending` reads `state = 'pending'` ordered by `seq`); set `state.ready = true` so a run without the guard would really submit; start `run`. Sync point: wait for `prepare_calls >= 2`, which means a first pass has completed (about one second through the interval tick, or less after `message_notify.notify_one()`); a wait for `prepare_calls >= 1` can assert between `prepare` and the guard and let a guard-dropping mutant survive some runs. Then assert the second message is still `pending`, `begin_calls` is 0 and the recorded envelopes are empty. No test pins the `has_earlier_open` guard in `run` today (`rg "has_earlier_open" src tests` finds only the store, `daemon/views.rs` and `run`). It guards against injecting an envelope over an uncertain delivery, a message-delivery path, so it is closed here and not left as a gap.

Mutants (tester, scratch): the exited branch continues instead of stopping; the exited branch skips `fail_open`; `prepare` skipped; the `Hold` check dropped; `has_earlier_open` check dropped (killed by the new pin); the human-sender condition dropped (recheck runs for agent senders too) or inverted; the recheck failure path skips `finish_attempt`; the recheck failure path or the delivery path skips `message_notify` (expected unobservable or no seam: the one-second interval delivers the next message inside the tests' wait, so timing is the only seam; the tester classifies); the recheck moved after `channel.begin()` (takes a ticket for a message that will be failed; the existing recheck test asserts only the recheck count, so the developer adds `begin_calls == 0` to it if the mutant survives, and says so); the exited branch returns `Continue` but still runs `fail_open` (killed by the `is_finished` wait in `an_exited_channel_fails_open_messages`); `begin` and `begin_attempt` swapped; the `DeliveryOutcome` mapping swaps `Unsubmitted` and `Failed`; a storage error returns from `run` instead of continuing the loop (probably no seam: the tester classifies). Each must fail a named test or be classified (equivalent, unobservable, no seam, gap) per AGENTS.md.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (judge: the commands; run the form AGENTS.md gives).
- `CS_DISABLE_VERSION_CHECK=1 cs check src/delivery.rs`: no Complex Method and no Bumpy Road at `run`, `deliver_next`, `next_deliverable` or `deliver_head`, and no new finding anywhere in the file (judge: the tester and the architect, who confirm the output; the baseline is Low Cohesion, one Bumpy Road plus one Complex Method at `run`, and four Code Duplication findings in the test module). Whole-tree cs not above 806.
- `rg "return Ok\\((true|false)\\)" src/delivery.rs` prints nothing; `rg "message delivery storage failed" src` prints exactly one line (judge: the commands).
- The new pin passes on the unchanged code before the refactor (shown by the developer) and on the final tree.
- The design read (consultant): one responsibility per new function, names in domain terms, no pass-through helper, the order in section 2 intact.

## 5. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| `run` has one caller | `src/daemon/launch.rs:403` | probed (`rg "delivery::run"`) |
| The body's early exits and their order | `src/delivery.rs:398-460` | read |
| `cs` baseline for the file | `cs check src/delivery.rs` | probed 2026-12-01 |
| No test pins the `has_earlier_open` guard in `run` | `rg "has_earlier_open" src tests` | probed |
| `begin_attempt` leaves the message `delivering` until `finish_attempt` | `src/store.rs:539-560` | read (`UPDATE ... SET state = 'delivering' WHERE state = 'pending'`, then an `attempts` row `started`) |
| `std::ops::ControlFlow` is not used in the tree yet | `rg ControlFlow src` | probed (no hit) |

## 6. Out of scope

`codex::run` (its own spec), the duplication in the `delivery.rs` test module (lines ~617-704), `Low Cohesion` of the file, `Store` async-wrapper duplication, the 400 ms recheck-window dependency of tests (recorded in spec 3in).

## 7. Amendments

1. (Tester pass m_10420: 15 mutants killed, 7 survived: 2 gaps, 3 no seam, 2 equivalent; the diff itself is accepted as a structural match.) Two survivors are pre-existing gaps in `run`'s behaviour, unchanged by the refactor but on the message-delivery path, where a gap needs the owner's approval to stay open, so they are closed here with two contract tests, shown PASSING on the current code, in the `mod tests` of `src/delivery.rs` (scope unchanged), and named for what they pin:
   - `a_storage_failure_does_not_stop_the_delivery_loop`: a storage error in a pass is logged and the loop goes on to its next wait (mutant: `run` returns on `Err`). Close the store (`Store::close` exists), start `run`, wait for `prepare_calls >= 3` (each pass calls `prepare` before the first store call, so a rising count proves the loop survived the failing passes; about two seconds through the interval tick), then assert the task has not finished. The developer checks that a closed store makes `next_pending` fail rather than hang, and says so.
   - `an_exited_channel_fails_only_its_own_sessions_open_messages`: with a second pending message for another recipient session on the same boot, an exited channel for `s1` leaves that message `pending` and marks only the `s1` message undeliverable (mutant: `fail_open(boot, None, ..)`).
   Recorded, not closed, as rows in `docs/verification-debt.md` (now required, no longer "if needed"), class no seam: skipping `message_notify` on the recheck-failure path, skipping it on the delivery path, and arming the two wake-up futures after `deliver_next`. All three change only wake latency; the one-second interval delivers inside every test's wait and the suite has no paused clock or injectable interval (`rg start_paused` is empty). What would close them: an injectable pass interval or a paused tokio clock. Recorded as equivalent, no row: moving the exit check after `next_deliverable` (fail_open still runs and the loop still stops on the normal path; the storage-error window is covered by the first pin's behaviour) and moving `message_notify` before `finish_attempt` (same task, the permit is consumed after the finish).
   Mutants for the tester's confirmation of the amendment: `run` returns on `Err`; `fail_open` with `None` for the session; the new tests unmutated 10 times each (flake check). The developer's `begin_calls == 1` assert in the recheck test (a total, stronger than the `== 0` the spec offered) is accepted: it kills both the recheck-after-begin and the missing-return mutants.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (harness `claude`, model not confirmed this session); developer (senior) Gemini 4 Hydrogen Medium for planning, working and advisor; tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 0; one architect amendment after the first tester pass (amendment 1).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the Why said "nine early `return Ok(true)`"; the code has six plus a trailing `Ok(true)` and one `Ok(false)` | counts and line numbers corrected |
| draft review | consultant | the new pin had no sync point: asserting after `prepare_calls >= 1` can run before the guard and let a guard-dropping mutant survive some runs | sync point `prepare_calls >= 2` and `state.ready = true` named in section 3 |
| draft review | consultant | the Why listed three jobs while the shape put two of them in `deliver_head` and rejected a separate recheck function | Why reworded to two jobs (the recheck is the last check before handing the envelope over) |
| draft review | consultant | section 2 did not say the recheck's `finish_attempt` and notify run only when `begin_attempt` returns `Some`, nor that the wake futures are armed before the pass | both added to section 2 |
| draft review | consultant | mutant list: the `DeliveryOutcome` mapping killers are integration tests; recheck-after-begin missing; notify skips expected unobservable | named killers, mutants and expected classes added |
| tester pass | tester | two pre-existing delivery-path gaps: `run` returning on a storage error, and `fail_open(boot, None, ..)`; both survived | amendment 1: two contract tests, both tester-confirmed killed |
| tester pass | tester | three timing-only survivors (two `message_notify` skips, wake futures armed late) and two equivalents | three `no seam` rows in `docs/verification-debt.md`; equivalents recorded |
| tester pass | tester | cleanup ran `rm -rf target/scratch` and deleted earlier sessions' untracked, gitignored scratch (tester plans for 3hq to 3ht, directories 3hx to 3ic, `cs/`); nothing tracked was touched, nothing recoverable | process deviation recorded; the amendment pass deleted only its own paths. Whoever creates scratch deletes only that |
| tester pass | tester | the spec's two exited-branch mutants are one patch | counted once |
| architect review | architect | process: the architect acted in the session (answers, a docs commit) before loading its role skill | recorded; skill loaded before any spec or assignment work |
| design read | consultant | nits: the second-message `NewMessage` literal appears three times in the test module (a helper belongs in the test-duplication spec); the new exited test covers the old one's checks; `next_deliverable` calls `prepare`; `deliver_next` could end in one `if let`; debt rows cite no mutant ids | all left as they are, recorded; the helper goes on the backlog with the `delivery.rs` test duplication |

Change tags: `deliver_next`, `next_deliverable`, `deliver_head`, `ControlFlow` in place of `Result<bool>`, the three new pins, the `begin_calls` assert, the three debt rows: engineering (the consultant confirmed). No cs-driven change. Tester: 23 executions over 22 patches in the first pass (15 killed, 7 survived: 2 gaps closed by amendment 1, 3 no seam, 2 equivalent) plus a confirmation pass (both new mutants killed, 10 of 10 flake runs). Whole-tree cs 806 -> 804; `src/delivery.rs` 7.86 -> 8.28 (the Complex Method and Bumpy Road at `run` gone).
