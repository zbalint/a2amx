# Spec 3it: split `Store::close` into shutdown request and thread join

## 0. Status

LOCKED after consultant review m_10596 (applied: pin 3 replaced by mode and WAL pins, optional sibling pin, mutation plan classified, claim rows). Context `a2amx-3it-store-close`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a2b8e7e`.

Scope (may edit): `src/store.rs` (`Store::close` and two new private methods, section 2); a `#[cfg(test)] mod tests;` line in `src/store.rs` and new `src/store/tests.rs` (the pins of section 3: `Store` is `pub(crate)` and `mod store` is private, so integration tests cannot reach it; the in-crate pattern is the one `src/delivery.rs` tests use, `Layout::new(tempdir)`, `layout.ensure()`, `Store::open(&layout, Limits::default())`). The architect (not the developer) updates row 11 of `docs/cs-false-positive-candidates.md` if the Sonar line moves, and `docs/verification-debt.md`.
Does not touch: `Store::open`, `run`, every other `Store` method and every free function in `src/store.rs` (the six Code Duplication findings are candidates rows 1 and 2, not this spec); `src/daemon/lifecycle.rs`; `src/delivery.rs`.

## 1. Why

`cs check src/store.rs` scores 8.95 with seven findings. One is real design: `Store::close` (line 156) is a Bumpy Road (two bumps). It does two separate jobs in one body: ask the store thread to shut down and wait for its answer, then join the thread off the runtime, and then it merges the two results by hand with nested matches. The other six are Code Duplication on the clone-arguments wrappers (lines 279, 300, 318, 338) and the two `EXISTS` queries (804, 839): candidate rows 1 and 2 of `docs/cs-false-positive-candidates.md`, unchanged here (a macro or a shared query helper would read worse than the repeated shape).

Rejected: one helper that takes both steps as closures (obscures two plain steps); returning `Result<Result<()>>` from the join step to keep the one early return (see the deviation below).

## 2. Target shape

`close` keeps its name, visibility and signature `(&self) -> Result<()>`.

- `close`: `let shutdown = self.request_shutdown().await; let join = self.join_thread().await;` then
  - shutdown error and join error: `shutdown_error.context(format!("joining store thread: {join_error}"))`;
  - shutdown error only: the shutdown error;
  - shutdown ok: the join result.
- `async fn request_shutdown(&self) -> Result<()>`: takes the sender out of `inner.sender`; none (already closed) is `Ok(())`; sends `Job::Shutdown(reply)`; send failure is `store thread has exited`; a dropped reply is `store thread exited while closing`; otherwise the thread's own result.
- `async fn join_thread(&self) -> Result<()>`: takes the handle out of `inner.thread`; none is `Ok(())`; joins it with `tokio::task::spawn_blocking`; a panic is `store thread panicked`; a failed blocking task is `joining store thread: {error}`.

Every error text is today's text. One deviation, deliberate: when the blocking join task itself fails (cancelled or panicked, not the store thread), today's code returns early with only that error and drops the shutdown result; the new code folds it into the join result, so a shutdown error is kept as the primary error with the join failure as its context (the text then reads `joining store thread: joining store thread: {error}`; accepted, not worth a distinct text). No seam can make `spawn_blocking` fail in a test, so this is classified unobservable.

Probe (text only, `cs check` without compiling): score 9.09, the Bumpy Road gone, six duplication findings left (the pre-existing candidates). The probe was not compiled.

## 3. Pins

Existing tests reach `close` through the daemon shutdown and the nine `store.close().await?` calls in `src/delivery.rs` tests (lines 666, 694, 723, 755, 773, 819, 864, 871, 917); `a_storage_failure_does_not_stop_the_delivery_loop` also runs operations after `close` and so pins "an operation after close fails" indirectly. None pins `close` directly. Characterization pins, written first in `src/store/tests.rs` and shown green on the base (contract tests), sharing one fixture that opens a store in a tempdir `Layout`:

1. `closing_twice_is_ok`: a second `close` finds no sender and no thread and returns `Ok(())`.
2. `an_operation_after_close_reports_a_closed_store`: `next_pending` after `close` fails with an error that says `store is closed`.
3. `close_fixes_the_database_file_mode`: open, `chmod 0644` the database file, `close`, the mode is `0600` (the shutdown reply runs `ensure_secure_files`; this kills a `request_shutdown` that drops the sender without sending the job).
4. `close_leaves_no_wal_file_behind`: after `close` the `-wal` sibling does not exist (SQLite removes it when the last connection closes, and `join_thread` waits for that). Deterministic on correct code; against a `join_thread` that skips the join it is a race and may pass, so the skip-join mutant is classified unobservable if it survives (reopening the file proves nothing: WAL mode takes no exclusive lock).
5. `close_reports_a_database_sibling_that_is_not_a_file` (optional, the developer probes the seam first): while the store is open, replace `messages.db-shm` or `-wal` with a directory, then `close` fails with `database sibling is not a regular file`. If SQLite or the store behaves differently, drop the pin and record the shutdown-error branch as no seam.

Not pinnable (no seam; named in the review record and added to `docs/verification-debt.md` by the architect): the send-failure, dropped-reply, `store thread panicked` and failed-blocking-join branches and the combined error text, which all need a store thread that dies.

Mutation plan (tester, scratch snapshot, every mutant under a timeout because two of them hang): `request_shutdown` returns `Ok(())` after taking the sender without sending (kill: pin 3); `request_shutdown` returns before taking the sender (hangs: pin 2 or any close by timeout); `join_thread` skips the join (unobservable or pin 4 by race); the shutdown error swallowed when the join succeeds (pin 5, else no seam); the combined error drops the join context (no seam); `close` runs the join before the shutdown (deadlock, killed by timeout); `join_thread` returns an error for a missing handle (pin 1). Each surviving mutant named and classified.

### Amendment 1 (after the tester pass and the design read)

The tester showed the combined-error text is pinnable: an in-crate test can kill the store thread through the private `Store::run` (a closure that panics) and then `close`. Section 3's "Not pinnable" list is corrected: only the send-failure, dropped-reply-without-panic and failed-blocking-join branches have no seam; the shutdown text that appears when the thread died races between `store thread has exited` and `store thread exited while closing`, so the pin asserts only the join context. Pin 6, `close_after_the_store_thread_panicked_reports_the_join_failure`, added by the architect (test-only, tiny-change exception; the tester confirms its kill of mutant M5). In section 2, "kept as the primary error" means the shutdown error is the root cause and the join failure its context (`{:#}` shows both). `close` carries a one-line comment for the join-after-failed-shutdown decision.

Pins 7 and 8 (amendment 1, architect-written, test-only): `finishing_an_attempt_that_does_not_exist_is_an_error` (`unknown attempt {n}`) and `finishing_an_attempt_whose_message_row_is_gone_is_an_error` (`unknown message sequence {seq}`; foreign keys switched off through `run` to delete the message row alone). They close the two `finish_attempt` rows of `docs/verification-debt.md`, which the tester showed were gaps (the in-crate module is the seam), not no-seam; both rows are removed in the accept commit.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
- `CS_DISABLE_VERSION_CHECK=1 cs check src/store.rs` reports no `Bumpy Road` and at most the six Code Duplication warns, score 9.09 or better; whole tree (`git ls-files '*.rs'` plus `src/store/tests.rs`, `cs check --file-list`, count `^warn:`) is 780 or fewer (781 before).
- `rg -n "fn (request_shutdown|join_thread)" src/store.rs` finds each once; no literal string changes in `close`'s three error texts and the two join texts.
- `git diff --stat` touches only the scope files.
- Judge for readability: the architect and the consultant (design read).

## 5. Claims (read or probed before locking)

| # | Claim | Where | How |
| --- | --- | --- | --- |
| C1 | `close` has one production caller and nine test call sites | `src/daemon/lifecycle.rs:237`; `src/delivery.rs` 666, 694, 723, 755, 773, 819, 864, 871, 917 | read (`rg -n "\.close\(\)" src tests`) |
| C2 | `Store` is `pub(crate)` and `mod store;` is private, so `tests/` cannot reach it; `src/delivery.rs:601-612` opens a store in a test with a tempdir `Layout` | `src/store.rs:96`, `src/lib.rs:46` | read |
| C3 | the file has no test module and no `tests/store*.rs` | `rg -n "mod tests" src/store.rs`; `ls tests` | probed: none |
| C4 | the probe removes the Bumpy Road | text probe (removed after lock) | probed: 9.09 |
| C5 | `let Some(x) = lock(..).take() else` drops the guard before the await; WAL mode takes no exclusive lock, so reopening proves no join | `src/store.rs` `open_database` | consultant read, reasoned; the developer compiles |

## 6. Out of scope

The wrappers and `EXISTS` twins; `Store::open` and its thread loop; any change of the error texts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (design read; pre-lock review model not confirmed); developer (senior) Gemini 4 Hydrogen Medium; tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 0 BLOCKED; 1 amendment (pin 6 and corrected no-seam list).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | pin 3 (reopen the database after close) does not pin the join: WAL mode takes no exclusive lock, so a reopen succeeds with the old thread alive | replaced by the file-mode pin (kills a shutdown that sends nothing) and the no-WAL-file pin (kills a skipped join, 0 of 20 runs passed); reopen dropped |
| draft review | consultant | the mutation plan listed mutants no pin could kill without naming them no-seam; two mutants hang rather than fail; "request_shutdown returns without sending" is not killed by pin 3 | plan rewritten with kills named, a timeout required, optional sibling-directory pin 5 added |
| draft review | consultant | claim C1 said two production callers (one, plus nine test calls); the indirect pin of "operation after close" in delivery tests was unnamed; the doubled `joining store thread:` prefix was unstated | C1 and section 3 corrected, the doubled text stated as accepted |
| tester pass | tester | the spec said the combined error text and the `store thread panicked` branch have no seam; a test can kill the thread through the private `Store::run` | amendment 1: pin 6 `close_after_the_store_thread_panicked_reports_the_join_failure` (architect-written, test-only; tester confirmed M5 killed 10 of 10) |
| design read | consultant | the spec was false after pin 6 (no-seam list); `close` carried no why-comment for joining after a failed shutdown; pin 6 discarded `run`'s result | spec amended, comment added above the match, `run` result asserted Err |
| tester pass | tester | debt rows for `finish_attempt` `unknown attempt` and `unknown message sequence` were classed no-seam; the new in-crate module is the seam, so they were gaps on a message-delivery path | pins 7 and 8 added (architect-written; tester confirms kills of mutants 12a and 12b); rows removed |
| design read | consultant | the word "primary" for the shutdown error was imprecise (`{}` shows only the join text) | amendment says root cause with the join failure as context |
| pre-push gate | Sonar | `rust:S2629` (eager `format!` in `.context(..)`, candidate row 11 of the false-positive list) reappeared as a new smell on the moved line and tipped the gate (15 of 14) | `close` uses `Err(shutdown_error).with_context(\|\| ..)`; pin 6 still passes; row 11 marked resolved |

Architect misses: the draft listed the store-thread-death branches as no seam without probing `Store::run` (the 3ir lesson, checking for a seam before claiming none, missed again); the draft pin 3 relied on reopen semantics I did not probe (WAL mode). Surviving mutants: none among the planned eight (M1, M3, M4, M5, M7, M8 killed; M2 and M6 hang and are killed by timeout). Still no seam: the send-failure branch and dropped reply without a panic, and a failed `spawn_blocking` (the doubled prefix path), which can only be reached by cancelling the runtime. Debt rows for the two `finish_attempt` bails are closed by pins 7 and 8 in this commit. Consultant addendum, not this spec: a panic inside a store job kills the store thread for good (no `catch_unwind` in the job loop; later operations fail with `store thread has exited`), which no memory, spec, doc or comment records as a decision (searched 2026-12-02; the loop dates from the first messaging-core commit and has no note on panics), so it is an unhandled edge, not a documented choice; the owner chooses between catching the panic per job and treating a dead store thread as fatal (own spec); the consultant's "may be intended" was speculation and is withdrawn. The six remaining Code Duplication warns in `src/store.rs` are candidate rows 1 and 2 of `docs/cs-false-positive-candidates.md`, unchanged.

Change tags: the `close` split and the two helpers: engineering (the consultant concurs: two real steps, the old body merged their results by hand); the six pins: engineering. No cs-driven change. `src/store.rs` cs 8.95 to 9.09 (Bumpy Road gone); whole tree 781 to 780 (to be confirmed below).
