# Spec 3j160: the MCP "send is never retried" test waits for one accept window, and transport_retry adopts call_tool

## 0. Status

LOCKED. Context `a2amx-mcp-retry-3j160-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `6847cf7` (local; `origin/develop` is `78adbfd`). Scan baseline: `target/scratch/cand-3j159` (279 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/mcp/transport_retry.rs`; `tests/mcp/main.rs` only to drop the `TryRecvError` import (`:9`, `use std::sync::mpsc::{self, TryRecvError};` becomes `use std::sync::mpsc;`) once nothing uses it. Does not touch: any other test file, `src`, `docs` other than this spec's own record.

Public test seam, unchanged: the `a2amx mcp` process over stdin and stdout against a scripted TCP daemon. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`mcp_send_never_retries_after_transport_loss` (`transport_retry.rs:76`, 71 lines, Bumpy Road with three bumps) hand-rolls two nonblocking `accept` spin loops and an `mpsc` stop channel: after the daemon drops the first `send_message` connection it polls for a retry until the main thread, having received the reply, signals stop. The sibling test `mcp_gives_up_after_one_retry_of_a_read` pins "no more connections" with the existing helper `accept_within(&listener, 200 ms)`; the send test says the same thing and needs the same helper. A nonblocking spin of `yield_now` is also a busy loop. The first accept becomes a blocking `accept` like every other scripted test in the file (the old spin never timed out either). The nine `tools/call` literals of the file (this test's and eight in the other tests) take the `call_tool` builder added by spec 3j159.

Alternatives rejected: a shared "accept the first connection" helper for the scripted tests (each already says `listener.accept().expect(..)` in one line); changing the 200 ms window (the sibling test and `channel.rs:42` use 200 and 300 ms).

## 2. Target shape

`mcp_send_never_retries_after_transport_loss` becomes:

- Server (`spawn_scripted_server`): `listener.accept()` the first connection, `expect_hello`, assert the request is `Request::SendMessage { .. }`, drop the stream, then `assert!(accept_within(&listener, Duration::from_millis(200)).is_none(), "a send must never be retried")`.
- Client: `mcp.send(call_tool(1, "send_message", json!({"to":"agent-review@host-a","subject":"Parser issue","message":"The daemon connection closed after the request."})))`, then the two old asserts (`code == "unknown_outcome"` and the exact message text), then `server.join().expect("send retry server")` last, as the siblings do (a mutant that routes the send through `read_request` yields `daemon_unreachable` or a success, never `unknown_outcome`, so the code assert kills it without any timing).
- The stop channel, the two spin loops, the `Accepted { id: "m_retry" .. }` reply and the `TryRecvError` import go. A send retried after a reconnect that still ends in `unknown_outcome` fails the test only through the server thread's assert (`join` returns `Err`); that window is the one new pin, and the old test caught the same case without a timing window.

Other tests in the file keep their server bodies; their `tools/call` requests use `call_tool(id, name, arguments)`: the dead-daemon test (`list_agents`, id 1, `json!({})`), the read-retry test, the parse-error test, the status-retry test (`message_status`, `json!({"id": "m_1"})`), the gives-up test, the reconnect test (ids 1 and 2) and the closed-listener test. Ids and arguments are unchanged.

## 3. Claims about the existing code

| Claim | Where | How verified |
| --- | --- | --- |
| The findings are `transport_retry.rs:76` Large Method (71) and Bumpy Road (3 bumps) | `target/scratch/cand-3j159/findings.tsv:176-177` | read |
| `accept_within(listener, timeout) -> Option<TcpStream>` exists in `tests/mcp/main.rs:76` and is used by `transport_retry.rs:210`, `:236` and `channel.rs:42` | `rg accept_within tests/mcp` | probed |
| `TryRecvError` is used only at `transport_retry.rs:117-118`; `mpsc` stays used in `main.rs` `read()` | `rg 'TryRecvError\|mpsc::' tests/mcp` | probed |
| A send is never retried: `send_message` goes through `send_request`, which has no retry; only `read_request` reconnects on `AttemptError::Io` | `src/mcp.rs:384-405`, `:484-515` | read |
| The first accept needs no timeout: the old nonblocking loop also spun forever if the process never connected | `transport_retry.rs:84-93` | read |
| A mutant that routes `send_message` through `read_request` makes the MCP reconnect immediately (loopback) before replying, well inside 200 ms | `src/mcp.rs:484-515` | read; the tester measures it |
| No other test depends on the old test's name | `rg mcp_send_never_retries tests docs` (the developer reports; historical specs may name it) | to probe |

## 4. Mutation plan (tester; scratch snapshot)

Product mutants in `src/mcp.rs`: `send_message` calls `read_request` instead of `send_request` (killed by this test, name the test); `read_request` retries twice (killed by the gives-up test); the `AttemptError::Io` arm in `read_request` returns without reconnecting (killed by the read-retry and status-retry tests). The tester states whether the old test killed each and whether the new 200 ms window kills the send mutants on three consecutive runs. Mutant A (`send_message` through `read_request`) is killed twice: by the client's code assert (no timing) and by the window. Mutant B, which the tester must write: `send_request` reconnects and retries once on `Io` and, when the retry fails, still returns `unknown_outcome`; only the server's window assert kills it, and the tester runs it three times in a row to show the 200 ms window holds. The test-side mutant "server assert dropped" is distinguished by B, not by A.

## 5. Acceptance

- `cargo test --test mcp -- --list` count before and after equal (40); `cargo test --test mcp` passes twice in a row; clippy `-D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression; the developer reports the formatted non-blank line count of the rewritten test (expected about 30).
- Architect: whole-tree scan against `cand-3j159`: both `transport_retry.rs:76` rows gone, none added.

## 6. Out of scope

`line_limits.rs`, `channel.rs`, `envelope.rs`, `process_environment.rs`, any production change, the 200 ms window value.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The mutation plan said a read-retry mutant leaves the client seeing `unknown_outcome`; `read_request` never yields that code (`src/mcp.rs:485-503`, `:555-561`), so the client's code assert alone kills it and the window pins nothing it was claimed to | Section 4 defines mutant A (killed twice) and a second mutant B that retries and still reports `unknown_outcome`, the only one the window catches |
| Draft review | consultant | §1 said six `tools/call` literals; the file has nine (eight in the other tests plus this one) | Count corrected |
| Draft review | consultant | Join before the asserts was the opposite of every sibling and its stated reason was weak | Asserts first, join last, like the siblings |
| Tester pass | tester (gpt-5.6-luna) | Its first mutant edit targeted the checkout's `src/mcp.rs` through an absolute edit header; no run used it | Restored byte-for-byte from HEAD at once and reported; the architect verified `git diff -- src` empty and the test diff checksum unchanged |
| Tester pass | tester | A `--exact` baseline ran 0 tests, one old-mutant command lacked `cd` and ran unmutated, one timeout came during compilation | Discarded and rerun before reporting |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, `timeout`, daemon count at the start): A, `send_message` through `read_request`, killed by the new test's code assert and window, and by the old test. B, `send_request` retrying once and still returning `unknown_outcome`, killed only by the new window (three runs, all failed; the old test passed it). Killed by new and old: `read_request` retrying twice, the `Io` arm not reconnecting, a broken reconnect after an unparseable reply, `daemon_unreachable` mapped to `internal`. No survivors. The old test lost no kill.

CodeScene: 279 to 277. `transport_retry.rs:76` Large Method and Bumpy Road gone; none added. `engineering`: the test now uses the helper its sibling test already uses; it also pins one case the old one did not (a retry that still reports `unknown_outcome`), at the price of a 200 ms wait.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
