# Spec 3id: a failed system-notice insert is retried, not lost

## 0. Status

LOCKED after consultant review m_10064 (all findings applied; no second review). Context `a2amx-3id-post-system-pin`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. A tests-only spec: it closes the gap recorded in `docs/verification-debt.md` for `Runtime::post_system` (spec 3hx, mutant 9). No production edit.

Scope (may edit): `tests/daemon_cli/notice_pins.rs` (one new test next to its QueueFull twin `refused_activity_post_leaves_tracker_unchanged`, `:115`, reusing `setup_activity_watcher` `:65`, `wait_for_peer_activity` and `wait_for_activity_notice` `:50`). `setup_activity_watcher` gains what the new test needs to start the daemon with `RUST_LOG=info` and `NO_COLOR=1` (extend its signature or its environment, no forked copy; existing callers keep their behavior), and the panic text of `wait_for_activity_notice` ("after freeing a queue slot") is generalized by one phrase. The architect deletes the closed ledger row; the developer does not touch `docs/verification-debt.md`.
Does not touch: any `src/` file, existing tests, `tests/fixtures/`.

## 1. Why

`send_activity` (`src/daemon/notices.rs:368-399`, the `post_system` call at `:381`) calls `tracker.announced(state)` only when `post_system` returns true. `post_system` returns false for `InsertError::QueueFull` and for `InsertError::Internal` (`:150-170`, the `Internal` arm at `:162`). A mutant that returns true in the `Internal` arm makes the daemon believe an activity notice was delivered when the insert failed, so the notice is lost for good: the tracker only repeats a transition until it is announced. No test fails on that mutant today.

The ledger row said the pin needs a failure seam on `Store::insert_message`. That is not true: the tests already open the real `state/messages.db` with `rusqlite` (`tests/broker/storage_and_retention.rs:173`), so a SQLite `BEFORE INSERT` trigger that raises an error makes the real insert fail without any production seam. This is the architect's earlier claim in the ledger being wrong; the ledger row is replaced when this spec is accepted.

Rejected: a production failure seam or a test store (more code, a second code path). The `QueueFull` arm is pinned by `refused_activity_post_leaves_tracker_unchanged` (`tests/daemon_cli/notice_pins.rs:115`); the tester names it as the killer of that mutant.

## 2. Pin

One new test in `notice_pins.rs`, built on `setup_activity_watcher` (watcher `w` with `--deliver hold`, watching `p`, which sleeps 20 s then prints once a second; thresholds 1 s / 1 s). Order, each step required:

1. Start the daemon with `RUST_LOG=info` and `NO_COLOR=1` (the precedents are `kill_and_down.rs:157`, `reset.rs:197`, `reset_audit.rs:9`; stderr goes to `log/daemon.log`). Setup returns with about 15 s of `p`'s sleep left.
2. Open the database with `rusqlite` at `home.join("state/messages.db")`, where `home` is the a2amx root the test passes to the daemon (in these tests the temp dir joined with `state`, so the file is `.../state/state/messages.db`: use the same join the daemon uses, and read it from `Layout::messages_db` if the test can reach it). Create `CREATE TRIGGER fail_system_insert BEFORE INSERT ON messages WHEN NEW.sender_session = 'daemon' BEGIN SELECT RAISE(ABORT, 'forced insert failure'); END;` (`messaging::SYSTEM_SESSION` is `"daemon"`; the trigger blocks only daemon notices, and the test sends no peer messages). Drop the connection after each DDL statement.
3. Wait until `p` is Working (`wait_for_peer_activity`), then wait for the log line `activity message acceptance failed` in `log/daemon.log` (one contiguous message string, `notices.rs:162-168`). This marker is required: without a failed attempt the mutant never runs its arm and the pin passes on it. Before the drop, assert the watcher has no activity message (it is on `--deliver hold`).
4. Drop the trigger. The watcher receives the activity notice (`wait_for_activity_notice`; the poll is 1 s, so about 1 s later). On the mutant (`Internal` arm returns true) the tracker is marked announced, `p` stays Working, no new transition happens and the wait times out.

Claims, all read (the green run on current code is the probe): a trigger error from another connection reaches `Store::insert_message` as an `Internal` error and not `QueueFull` (`store.rs:232-235`, the queue limit is a count check at `:502`); `ensure_secure_files` only chmods existing files; the schema is checked only at open; the tracker repeats a transition until announced (`activity.rs:47-70`); a busy-snapshot error at the moment of a DDL statement is `Internal` too and costs at most one extra retry a second later.

The developer shows the pin passing on current code and failing on the `Internal` mutant (a scratch edit of `src/daemon/notices.rs` restored by checksum), runs it 10 times serially (about 25 s each) and the daemon_cli binary 3 times at default threads.

## 3. Acceptance

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; the pin as stated; whole-tree cs not above 822; new file cs 10 or the finding dispositioned. Tester: applies the `Internal` arm mutant and the `QueueFull` arm mutant one at a time in a scratch copy and names the killing test; names `refused_activity_post_leaves_tracker_unchanged` as the killer of the `QueueFull` mutant and checks no state is left outside the temp dir. Design read by the consultant.

## 4. Out of scope

Production edits; the `notify_one` removal row (still `no seam`); other `post_system` callers (presence, exit, heartbeat) which ignore the result.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (read-only); developer a2amx-senior-developer (agy, Gemini 4 Hydrogen Medium, no advisor); tester a2amx-tester (omp, opencode-go/deepseek-v4.1-flash, advisor attached). BLOCKED/amend cycles: 0. Design read: none (one new test; the consultant reviewed the spec).

| Found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Earlier, in the ledger | architect | The ledger row for `post_system` said the pin needed a failure seam on `Store::insert_message`; that was wrong: a SQLite trigger on the live `messages.db` injects the failure | The row is removed; spec 3id pins it |
| Draft review (m_10064) | consultant | A QueueFull twin test exists (`refused_activity_post_leaves_tracker_unchanged`) in `notice_pins.rs`, so the new test belongs there, not in a new file; `RUST_LOG` was cited from the wrong file; the failed-attempt marker is required (without it the pin passes on its mutant); DB path unclear; line anchors | Applied before locking |
| Implementation | architect | `setup_activity_watcher` got a bare `info_log: bool` | `engineering`: removed; the daemon always starts with info logging (m_10101) |
| Tester pass (m_10107) | tester | No finding; the Internal-arm mutant, the QueueFull-arm mutant, a tracker-announce-before-result mutant and a test-side probe (trigger never fires) all killed; 10 serial runs and 3 binary runs clean | none |

Closed ledger row: `Runtime::post_system` Internal arm (mutant: returns true). The `notify_one` row stays (no seam). Tag: `engineering`. Whole-tree cs unchanged at 821.
