# Spec 3j239: a Codex receipt lookup uses `thread/turns/list` and cannot take the session down

## 0. Status

LOCKED. Backlog I36. Reviewed by the consultant before lock. Scope: `src/codex.rs`, `tests/common/fake_codex.rs`, `tests/codex/`.
Also one row in `docs/verification-debt.md` (§4). Main checkout, branch `develop`, context
`a2amx-flake-repro-2026-12-29`. The architect adds the CHANGELOG line and closes I36.

## 1. Why

The poller confirms a delivery by looking for the message in the Codex thread with
`thread/items/list`. Codex 0.180.0 answers `-32601 thread/items/list is not supported yet`. The
error fails the whole poll: the link is marked `app_server_down`, the awaited receipt is never
cleared, its 120 s give-up (reached only on a successful empty answer) never runs, and every later
message to the session is held until it is restarted. The failure is logged at debug level only.

## 2. Change, `src/codex.rs`

1. `find_message` calls `thread/turns/list` with `{"threadId", "limit": 3, "sortDirection":
   "desc", "itemsView": "full"}` and searches the `items` of every returned turn (`data[].items[]`)
   for the `userMessage` with the message's `clientId`. The `full` view is required: the default
   `summary` view is a display summary. `ITEMS_PAGE` goes.
2. A lookup that fails never marks the app-server down. It counts as "not found": the observed
   thread state is still published, and the 120 s give-up applies to it as to an empty answer.
3. A lookup rejected by the server (`CallError::Rejected`) keeps the connection. A transport
   failure (timeout, closed connection, oversized frame) drops it, so the next pass reconnects.
4. A failed lookup is logged with `tracing::warn!` once per awaited message, later ones with
   `debug!`. The error text comes from the server: log at most 200 characters of it, with `?`
   formatting, never raw.
5. In `run`, the first failed poll, and the first after a successful one, is logged with `warn!`;
   repeats with `debug!`. (The link starts as `app_server_down`, so a change of the link state
   alone would miss a server that never worked.)

No fallback to `thread/items/list`.

## 3. Test fake and tests

- The fake serves `thread/turns/list` (newest turn first, `items` filled only for
  `itemsView == "full"`, otherwise empty) and no longer serves `thread/items/list`, so it answers
  it as unsupported. It gains a switch that makes `thread/turns/list` rejected with a given
  message, and one that makes it close the connection; both can be turned off again.
- The fake counts `thread/turns/list` calls. New tests in `tests/codex/`, one for each switch:
  the test waits for at least three failed lookups, then checks a second message is held with
  `in_flight` (never `app_server_down`); after the switch is off and the first message is in the
  thread, the first gets `native_receipt` and the second is submitted. With the rejection switch
  the connection count does not change across the failed lookups; with the close switch it grows.
- A test where the awaited message is in the second newest turn and is not that turn's first item
  still gets the receipt.
- The existing receipt tests must fail against the new fake with the old `src/codex.rs`.

## 4. Out of scope, and what this does not guarantee

This isolates a failing receipt lookup only. Still open, unchanged by this spec:

- a `thread/read` or `thread/loaded/list` failure (also on one stale loaded thread) fails the
  whole observation; a `record_receipt` that keeps failing marks the link down;
- the 120 s give-up is not a deadline: it needs a completed poll with a thread and no hold;
- the awaited message keeps no thread id, so after `/new`, or three newer turns, the lookup can
  miss it; a `full` page is not bounded in bytes and one over 16 MiB drops the connection. Each
  ends in the give-up, with no receipt.

Also out of scope: `turn/start`, the delivery loop, the give-up duration. The give-up under a
permanent rejection has no test seam (120 s constant): add a row to `docs/verification-debt.md`.

## 5. Acceptance

- Red first: new fake and tests against the unchanged `src/codex.rs` fail. Then green.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
- After install (owner): two messages in a row to a Codex session both arrive, and the first
  reports `native_receipt`.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| Codex 0.180.0 rejects `thread/items/list` | throwaway app-server, empty `CODEX_HOME` | probed |
| It serves `thread/turns/list` without the experimental capability; with `itemsView: "full"` the turn's `userMessage` carries `clientId` and the text | same, one `turn/start` against a closed model port | probed |
| Before the first user message `thread/turns/list` is rejected as not materialized | same | probed |
| Any lookup error fails `poll` and marks the link down | `src/codex.rs` `settle`, `poll`, `run` | read |
| A message sent into a running turn appears in that turn's `full` items once the model stream is open; with a model request that never answered it was not yet listed after 3 s | two probes, local model stubs | probed |

## Amendment 1

The daemon's log filter shows only errors unless `RUST_LOG` is set, so §2.4 and §2.5 as written
log nothing on a default install.

1. Every `warn!` in §2.4 and §2.5 is `tracing::error!`; the `debug!` repeats stay.
2. The error text in the poll failure lines of §2.5 is bounded and escaped exactly as in §2.4
   (200 characters, `?` formatting), through one shared helper.
3. The give-up condition is computed once in `settle`, not once per arm.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (a2amx-consultant, model not stated);
developer Antigravity CLI, Gemini Helium (Medium), planning and advisor models not stated; tester
OMP, `openai-codex/gpt-6.1-terra`, other model slots not stated. BLOCKED/amend cycles: 0.

| Found in | By | Problem | Resolution |
| --- | --- | --- | --- |
| before the draft | architect | The poller's `thread/items/list` is unsupported by Codex 0.180.0; the test fake served it, so tests stayed green | this spec |
| draft review | consultant | The draft promised more than it isolates (other failures can still hold a session; 120 s is not a deadline; no thread id is kept) | §4 lists the exclusions |
| draft review | consultant | Tests could pass without any failed lookup happening, and could not tell a kept connection from a new one | lookup count and connection count in §3 |
| draft review | consultant | A transition-only log would miss a server that never worked; server error text would be logged raw | §2.4, §2.5 |
| draft review | consultant | A message steered into a running turn was unverified | probed before lock |
| architect review | architect | The spec asked for `warn!`, which the default log filter drops; the consultant review missed it too | Amendment 1 |
| tester pass | tester | Keeping a dead connection after a transport failure survived the tests | the fake counts requests after close |
| tester pass | tester | Limit 2 survived; the second-newest test could pass with a newest-only lookup | third-newest turn inserted under one lock |
| tester pass | tester | Log levels and the 200-character bound have no test | verification debt |
| after the push | architect | Four new CodeScene findings were pushed (98 to 102): Bumpy Road in `src/codex.rs`; Bumpy Road and Complex Method on `serve` and Large Method (79 lines) on `answer` in `tests/common/fake_codex.rs` | open; to be fixed by their own spec |
