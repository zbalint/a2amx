# Spec 3j183: the OMP test server tolerates a reset connection

## 0. Status

LOCKED.

Scope: `tests/omp_extension/harness.mjs` and a new `tests/omp_extension/harness.test.mjs`. No production code, no
change to `extension/`, no other test.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context `a2amx-omp-harness-reset-3j183-2026-12-24`.

## 1. Why

CI run of `269aad9` (run 51515899524) failed twice in `omp_extension` with
`Error: read ECONNRESET` raised as an uncaught exception after the tests had ended. The test server's accepted sockets
have no `error` listener. A fake bridge process that exits with unread input resets its connection, and Node then turns
the server's read error into an uncaught exception, which fails the run. The commit under test did not touch the
harness or the extension, so the failure is an older intermittent one. The missing listener is the plausible cause, not a proven one: the CI log does not name the emitter. Rejected: rerunning until green; swallowing
every socket error.

## 2. `tests/omp_extension/harness.mjs`

In `startServer`'s `connection` handler add an `error` listener on the accepted socket: an error whose `code` is
`ECONNRESET` is ignored, any other is thrown again. A comment says why the reset is expected. Only these accepted bridge sockets get the listener (their peer is always the
fake bridge child). Ignoring the reset resolves no frame waiter, so an active connection that resets still fails its
frame expectation by timeout.

## 3. `tests/omp_extension/harness.test.mjs`

One test, `a connection reset by the bridge side does not fail the run`, with the node:test option
`{ timeout: 10000 }` so a missing `close` fails. Start the server and register `t.after` cleanup at once (destroy the
client if there is one, then `await server.shutdown()`). Connect a plain `net` client to `127.0.0.1`, take the
connection from `waitForConnection(1)`, create the close promise with `connection.socket.once("close", resolve)`,
call `client.resetAndDestroy()`, await the promise and assert its `hadError` argument is `true`. The test must not add
an `error` listener to the accepted socket, directly or through `events.once` (which adds one): that would handle the
reset itself and the test could not fail without the fix.

## 4. Out of scope

`fake_bridge.mjs`, existing tests, `tests/omp_extension.rs`, timeouts, the CI workflow. A test 4 frame timeout seen
once in the same CI rerun is not explained by this spec and is not addressed.

## 5. Acceptance

1. Red first: the new test without the harness change fails, and the output names `read ECONNRESET` (a timeout does
   not count).
2. `cargo test --test omp_extension` passes with the change (`A2AMX_REQUIRE_NODE=1`), 20 repeated runs.
3. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 6. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| accepted sockets get only a `data` listener | `tests/omp_extension/harness.mjs`, `startServer` | read |
| the fake bridge calls `process.exit` right after `socket.end()` | `tests/omp_extension/fake_bridge.mjs` | read |
| a child exiting with unread input raises `uncaught read ECONNRESET` in a server without an `error` listener | standalone Node 24 probe, 3 of 3 | probed |
| that this is the source of the CI error | inferred from the message and the harness | not proven |
| `resetAndDestroy` on a client gives the accepted socket `close` with `hadError` true and, without an `error` listener, an uncaught `read ECONNRESET` | standalone probe | probed |
| the runner picks up every `tests/omp_extension/*.test.mjs` | `tests/omp_extension.rs` | read |

## Amendment 1

The tester's pass found that a listener swallowing every error survives the tests, and that nothing pins that a reset
leaves a frame expectation failing. `tests/omp_extension/harness.test.mjs` changes:

- in the existing test, before the reset, start `server.waitForFrame(connection, () => false)` and, after the close,
  `await assert.rejects(..)` it with `/timed out waiting for bridge frame/`. The rejection handler must be attached
  where the promise is created, so the wait cannot surface as an unhandled rejection;
- a second test, `a socket error other than a reset is thrown`, with the same server, cleanup and client setup: it
  asserts that `connection.socket.emit("error", error)` throws that same error, for an error with `code` `EPIPE`.

Acceptance additionally: a listener that ignores every error fails the second test, and a listener that resolves the
pending waiters on `ECONNRESET` fails the first.

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| after the push of `269aad9` | CI, architect | an intermittent uncaught `read ECONNRESET` failed the OMP Node tests, twice | this spec |
| draft review | architect | the draft's test added its own `error` listener and so could not fail without the fix | fixed before the consultant review |
| draft review | consultant (GPT-6) | cleanup registered too late, `events.once` would mask the fix, the close wait was unbounded, and the cause was stated as proven | fixed before lock |
| tester pass | tester (deepseek) | a listener swallowing every error survived, and nothing pinned that a reset leaves a frame wait failing | Amendment 1 |

Checks: developer red first, 20 repeated runs, 2 amendment mutants; tester red mutant, swallow-all mutant and repeated load runs; architect 2 mutants (both caught). Fresh `cargo fmt --check` and clippy clean, `cargo test` with `A2AMX_REQUIRE_NODE=1` 2374 passed, 0 failed, 3 ignored. CodeScene 203 to 203. The CI cause is inferred from the message and a probe, not proven. Change tag: `engineering`.
