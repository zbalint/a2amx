# Spec 3j244: a daemon that stopped holds no lock

## 0. Status

LOCKED. Scope: `src/daemon/lifecycle.rs`, `src/daemon.rs` (the `lock` field's type and its import only; `File` stays imported there for its other use),
`tests/daemon/daemon_lifecycle.rs`. Does not touch: `src/gateway_proc.rs`, `tests/common`,
other files, `docs/`, `CHANGELOG.md`, `AGENTS.md`. Main checkout, branch `develop`. Context
`a2amx-daemon-lock-3j244`. Public seam: `Daemon::start` and `Daemon::shutdown`.

## 1. Why

The daemon releases `run/daemon.lock` only by closing its file descriptor. An `flock` belongs to
the open file description, which a forked child shares between `fork` and `exec` although the descriptor
is close-on-exec. The suspected failure: a child forked just before the daemon closes keeps the lock a moment longer, so
a start that follows a shutdown (or a failed start) can be refused with "another a2amx daemon is
running for this a2amx directory". Tests that restart a daemon have failed with that error under load;
`tests/common::start_daemon_in` retries the error for that reason, and
`daemon_lifecycle.rs::partial_bind_failure_releases_addresses_and_lock_and_parents_are_private`
starts again without the retry.

Alternative rejected: add the retry to that test. It leaves the product refusing a start for a
daemon that is gone.

## 2. `src/daemon/lifecycle.rs` and `src/daemon.rs`

A private type in `lifecycle.rs` owns the locked file and unlocks it when dropped:

- `pub(super) struct DaemonLock(File)` with `impl Drop` calling
  `rustix::fs::flock(&self.0, FlockOperation::Unlock)`. A failure is logged with
  `tracing::warn!`; closing the file follows either way.
- `acquire_lock` returns `anyhow::Result<DaemonLock>`. The guard is built inside its
  `spawn_blocking` closure, directly after the successful `flock`, so a cancelled start cannot
  drop a bare locked `File`.
- `Daemon::lock` becomes `Option<lifecycle::DaemonLock>`.

The one type covers the three release points: `shutdown`, a `start` that fails after the lock is
taken, and dropping a `Daemon` without `shutdown`. No call site gains an explicit unlock. The
order in `shutdown` (address files removed, then the lock released) is unchanged. A refused
second start never holds a `DaemonLock`, so it cannot unlock the running daemon's lock. The
daemon hands its lock to no other process: `daemon start` spawns the foreground process, which
takes the lock itself, so no intended holder loses it.

## 3. `tests/daemon/daemon_lifecycle.rs`

A new test, `shutdown_releases_the_lock_even_while_a_copy_of_its_descriptor_is_open`:

1. `common::start_daemon()`.
2. Find the descriptor in `/proc/self/fd` whose link is the canonical path of the directory's
   `run/daemon.lock`, and duplicate it (the duplicate shares the open file description, as a
   forked child's copy does). Use `BorrowedFd::borrow_raw` only for an immediate
   `try_clone_to_owned` while the daemon still owns the descriptor; do not reopen the `/proc`
   link (that is another description) or take ownership of the original. Skip a `NotFound` from
   reading unrelated links; fail if no descriptor matches. `unsafe` needs its `// SAFETY:` comment.
3. `shutdown`.
4. `Daemon::start` on the same root, called directly (not through the retrying helper), succeeds
   while the duplicate is still open. Shut it down, then drop the duplicate explicitly.

It must fail before §2 with the "another a2amx daemon" error.

## 4. Out of scope

The gateway's lock, the retry in `tests/common::start_daemon_in` (kept; removing it is a later
decision once this has run for a while), any change to start or shutdown order.

## 5. Acceptance

1. The new test fails on the old code with that error (developer shows it) and passes after.
2. `cargo test --test daemon`, `cargo clippy --all-targets -- -D warnings`,
   `cargo fmt --check` pass.
3. Tester: removing the `Drop` body makes the new test fail; the existing
   `state_is_owner_only_and_exclusively_locked` still fails if the lock is not taken
   exclusively. Both mutants are isolated (no re-exec path).
4. Architect: `scripts/codescene-count.sh` scan of `HEAD` and of the index, then `compare`, adds
   no finding; the full `cargo test` passes before the push.

## 6. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| The lock is released only by dropping the `File` | `src/daemon/lifecycle.rs`: `shutdown`, `acquire_lock`, the `lock` field | read |
| An `flock` survives closing one descriptor while a duplicate is open, and `LOCK_UN` through any copy releases it | Python probe on this machine | probed |
| A forked child's copy keeps the lock after the parent closes, and `LOCK_UN` frees it while the child lives | consultant's Python probe with a fork | probed |
| This caused the observed test failures | the comment in `start_daemon_in` calls it suspected | not verified |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (a2amx-consultant, model not stated);
developer Antigravity CLI, Gemini Helium (Medium), one model slot; tester OMP,
`opencode-go/deepseek-v4.1-flash`. BLOCKED/amend cycles: 0.

| Found in | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | A cancelled start could drop a bare locked file; the test's descriptor handling and the cause's certainty were loosely stated | amended before lock |

The new test fails on the old code and with an empty `Drop` body (developer, tester, rerun by the
architect); a shared instead of exclusive lock fails the exclusivity test (tester). Releasing on
drop without `shutdown` has no test of its own: the guard type gives it. That this race caused
the past test failures is not verified. CodeScene stays at 98 with nothing added. The change is
`engineering`. Consultant did not review the built diff.
