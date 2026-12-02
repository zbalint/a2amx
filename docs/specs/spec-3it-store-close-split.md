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
