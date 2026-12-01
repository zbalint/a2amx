# Spec 3ip: split `codex::run` into one poll with named steps

## 0. Status

LOCKED after consultant review m_10441 and its correction m_10442 (all findings applied; no rule changed, so no second review). Context `a2amx-3ip-codex-run`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog batch D, the part left after specs 3in and 3io. A behaviour-preserving refactor; any gap the mutation pass finds on the receipt or state path is closed by an amendment pin, not left open.

Scope (may edit): `src/codex.rs` (`run` and the new items below; the file has no test module, and pins an amendment may add go in `tests/codex/`, with a restart seam in `tests/common/fake_codex.rs` if section 3 says so), `docs/verification-debt.md` only if a row is needed.
Does not touch: `observe`, `find_message`, `Link`, `LinkState`, `Awaiting`, `Rpc`, the websocket code (`Rpc::receive` has its own Bumpy Road finding at `src/codex.rs:284`, a separate follow-up), `daemon::record_receipt`, `src/daemon/launch.rs` (the one caller keeps `codex::run(session, link, store, boot)`), `src/delivery.rs`, CHANGELOG, any other file.

## 1. Why

`codex::run` (`src/codex.rs:707`) is one loop whose body is an inline `async` block holding five jobs: connect to the app-server if there is no connection, observe the thread, settle the message the daemon is waiting to see (read the thread's items, record the receipt, decide the wait is over), publish the new state into the `Link` and wake the delivery loop, and, in the error arm, mark the app-server down. `cs check src/codex.rs` reports a Complex Method (cc 15) and a Bumpy Road (2 bumps) there. The block exists only so a poll can use `?` and the loop can keep one `rpc` across polls.

Target shape (the developer may change names, not the responsibilities or the order of effects in section 2):

- A private struct `Poller { session: Arc<Session>, link: Arc<Link>, store: Store, boot: String }`: the four values the poll task owns for its lifetime, built once by `run` and never partly filled; each step borrows the subset it needs (`settle` the store and boot for the receipt, `publish` and `mark_down` the link and session). `run` keeps its signature and builds it; `run` is then only the loop: tick, stop when the session exited (`link.kill()` then return), `poll` (`Err` drops the connection and marks the app-server down), nothing else.
- `async fn poll(&self, rpc: &mut Option<Rpc>) -> anyhow::Result<()>`: connect when `rpc` is `None`, `observe`, `settle` the awaited message, `publish`.
- `async fn settle(&self, rpc: &mut Rpc, observed: &Observed) -> anyhow::Result<bool>`: the awaited message of the link, if any: look for it in the observed thread with `find_message`; found with the exact envelope text records the receipt, found at all or given up after `RECEIPT_GIVE_UP` with no hold reason means settled (`true`). Returns whether the wait is over. The snapshot of `awaiting` is taken under the lock and the lock is released before any await.
- `fn publish(&self, observed: Observed, settled: bool)`: under the link lock, clear `awaiting` when settled, derive the reason (`observed.reason`, else `in_flight` while still awaiting), store reason and thread, and notify the delivery loop when anything changed or the wait ended.
- `fn mark_down(&self)`: set the reason to `app_server_down` and notify only when it was not already that. `Link::down` (`src/codex.rs:394`, used by `CodexChannel` at `src/delivery.rs:266`) sets the same reason without a notify and without reporting a change; `mark_down` stays separate because it must notify on change and `Link` and `src/delivery.rs` are out of scope. The `tracing::debug!` line stays in `run`'s `Err` arm, before `mark_down`: it logs the poll, not the marking. The first poll's connect failure does not notify (the link starts as `app_server_down`, `src/codex.rs:358`): unchanged.
- The lock rule needs no new test: `run` is spawned (`src/daemon/launch.rs:423`), so its future must be `Send`, and a `std::sync::MutexGuard` held across an `await` does not compile. Keep the current `let mut state = link.lock();` after the last `await`. `settle` keeps discarding the `bool` of `record_receipt`. The dead `let Some(connection) = rpc.as_mut() else { return Ok(()) }` branch may go if `poll` obtains the connection without it (behaviour-neutral); nothing else about the connect step changes, and the interval stays `tokio::time::interval(POLL)`.

Rejected: free functions with the four values as separate arguments (five parameters, the Excess Arguments shape cs already flags elsewhere); a trait for the app-server (one implementation, no second use); making `settle` and `publish` one function (the first awaits, the second holds a lock and must not); moving the poller to another module (it owns Codex link state next to `Link`, and the file's cohesion finding is out of scope).

## 2. Order of effects (must not change)

Every 500 ms (`POLL`): tick → session exited? (`link.kill()`, stop) → connect when there is no connection → `observe` → copy `awaiting` (id, envelope, since) under the lock, release it → when both an awaited message and a thread exist: `find_message`; a hit with text equal to the envelope records the receipt (`daemon::record_receipt`), any hit settles; no hit settles only when `since.elapsed() >= RECEIPT_GIVE_UP` and `observed.reason` is `None` → lock → clear `awaiting` when settled → reason = `observed.reason`, else `in_flight` while `awaiting` is set → `changed = reason or thread differs` → store → notify when `changed` or settled. Any error in the poll: `tracing::debug!` with the text `Codex app-server poll failed`, drop the connection, set `app_server_down`, notify only when the reason changed to it. A failed poll leaves the state the steps before it already wrote (a recorded receipt stays recorded) and nothing else.

## 3. Pins

Existing killers (read, `tests/codex/delivery.rs`): `a_message_reaches_the_codex_thread_and_the_thread_item_becomes_the_receipt`, `without_a_loaded_thread_the_message_waits`, `an_open_approval_dialog_holds_delivery_until_it_closes`, `the_most_recently_updated_thread_receives_the_message`, `a_second_message_waits_until_the_first_shows_up_in_the_thread`, `a_thread_item_with_different_text_is_no_receipt`, `a_rejected_turn_makes_the_message_undeliverable`, `a_dead_app_server_makes_the_message_wait`; `tests/harness_infer.rs` pins the reason names; `killing_the_session_stops_its_app_server` (`tests/codex/app_server_launch.rs:309`) pins the exit path. `RECEIPT_GIVE_UP` (120 s) has no clock seam and no test (`rg RECEIPT_GIVE_UP tests` is empty): the tester classifies a mutant of it; a gap on the receipt path is closed by an amendment pin, not left open.

Expected survivors the tester classifies first, so nobody is surprised (consultant read, not yet run): `a_dead_app_server_makes_the_message_wait` kills the poller's error arm only by timing: `CodexChannel` marks the link down itself when its own connect fails and the link reason is still `None` (`src/delivery.rs:255-266`). If the send reaches the delivery loop before the next failed poll, that hides "`app_server_down` not set on error" and "notify never"; if a correct poller has already set the reason, delivery never connects and the mutated poller is caught. So these are survivors or kills depending on a race: the tester runs each several times, reports the counts, and a kill that is not deterministic counts as a gap. The tester looks for a view that shows the link's reason without a pending send; if one exists, a deterministic pin on it closes the mutants, else the pin observes it through a second held message, else they are `no seam` rows. "`rpc` not dropped on error" survives because the fake app-server (`tests/common/fake_codex.rs`, `FakeCodex::stop` aborts its accept task for good) cannot be restarted: a restart is a new test seam. If the tester shows the mutant survives, an amendment adds a `FakeCodex` restart (rebind the same socket) and a recovery pin; amendments may then edit `tests/common/fake_codex.rs` and `tests/codex/`, nothing else. "`link.kill()` dropped, return kept" is probably equivalent (`Child` is killed on drop). "Notify on settle dropped" and "`changed` ignoring the thread" are probably equivalent or unobservable (the reason changes on the same poll). "Reason `in_flight` not derived" is timing-dependent (`Link::expect` already sets it): the tester reruns its killer several times.

No new test is required by this spec: it is structure only. The mutation pass decides what is missing.

Mutants (tester, scratch): the exit check skipped or `link.kill()` dropped; connect skipped when `rpc` is `None`; `rpc` not dropped on error; `app_server_down` not set on error; `app_server_down` notify always or never; the receipt recorded without the text comparison, or never; settled on a hit with different text left as `false`; give-up condition dropped, or its `observed.reason.is_none()` guard dropped; `awaiting` not cleared when settled; reason `in_flight` not derived; `changed` ignoring the thread; the notify on settle dropped; `record_receipt`'s error swallowed instead of propagated; `observed.reason` and the derived `in_flight` swapped in precedence (a hold must win); the `awaiting` snapshot taken before `observe`; `interval` replaced by a plain sleep. (A lock held across `find_message` does not compile because the spawned future must be `Send`; it is not a mutant.) Each must fail a named test or be classified (equivalent, unobservable, no seam, gap) per AGENTS.md.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (AGENTS.md form). The Codex tests need no Node and run in the normal suite.
- `CS_DISABLE_VERSION_CHECK=1 cs check src/codex.rs`: no Complex Method and no Bumpy Road at `run`, `poll`, `settle`, `publish` or `mark_down`; no new finding in the file; the baseline is Low Cohesion, Bumpy Road at 284 (`Rpc::receive`), and Bumpy Road plus Complex Method (cc 15) at `run`. Whole-tree cs not above 804 (judge: the tester and the architect).
- `rg "Codex app-server poll failed" src` prints exactly one line; `rg "codex::run" src` prints exactly the one caller in `src/daemon/launch.rs`.
- The design read (consultant): one responsibility per function, names in domain terms, `Poller` is a real group (the context of one poll task, built once; each step borrows what it needs) and not a bag, no pass-through helper, the order in section 2 intact.

## 5. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| `run` has one caller | `src/daemon/launch.rs:423` | probed (`rg "codex::run"`) |
| The body, the error arm and their order | `src/codex.rs:707-774` | read |
| `cs` baseline of the file | `cs check src/codex.rs` | probed 2026-12-01 |
| Receipt state and notify behaviour are pinned by eight tests | `tests/codex/delivery.rs` | read (names); bodies to confirm by the consultant |
| `RECEIPT_GIVE_UP` appears in no test | `rg RECEIPT_GIVE_UP tests` | probed (no hit) |
| `Link::lock` is the poison-tolerant helper; `Link::kill` is private to the module | `src/codex.rs:364,398` | read |
| `observe` and `find_message` return `CallError`, and `?` converts it into `anyhow::Error` | `src/codex.rs:621,673` | read (the current block does the same) |

## 6. Out of scope

`Rpc::receive` Bumpy Road (line 284), `Low Cohesion` of `codex.rs`, `observe`'s structure, any change to timings, reason names, the `POLL` and `RECEIPT_GIVE_UP` values, the app-server protocol.
