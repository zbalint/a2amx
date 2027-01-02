# Spec 3j265: give the OMP extension's state its owners

## 0. Status

LOCKED. Branch `develop`, main checkout. Context `a2amx-3j265-omp`.

**Scope:** `extension/omp.ts` and a new `tests/omp_extension/state_owners.test.mjs`. Does not touch
`src/omp.rs`, `tests/omp_extension.rs`, the existing test files, `docs/` or the owner's `AGENTS.md`
change. Public test seam: the rendered extension driven through host events and the fake bridge.

## 1. Why

`a2amxExtension` in `extension/omp.ts` is one closure whose handlers share about 20 mutable
bindings, so no rule about receipts, tool calls, state reports or the bridge child can be read or
changed on its own. CodeScene reports `Overall Code Complexity` on the file and two
`Complex Method` findings (the receipt expiry and the `session_start` handler). Splitting only those
two methods would clear all three and leave the shared state; that is rejected. Splitting into several
source files is rejected: the file is installed as one, and the coverage report maps the rendered
file to `extension/omp.ts` line for line.

## 2. Target shape

All in `extension/omp.ts`, as factory functions beside the existing pure helpers. Each owns its
bindings; nothing else reads or writes them. Names of methods may differ where a better domain name
exists; the ownership may not.

| Owner | Owns | Is given | Offers |
| --- | --- | --- | --- |
| `createReceipts` | `fifo`, `late`, deferred receipts, the delivering and draining flags | `send(frame)`, `report(force)`, `deliverPrompt(envelope, idle)` or `pi` | deliver a frame, observe an ended message, note host pending and expire (F02: two steps), prune and forget late entries, queue length, whether a delivery is running |
| `createToolCalls` | `pendingCalls`, the request id | `send(frame)`, whether the bridge is ready | register the tools, take an MCP response, reject all |
| `createStateReports` | the poll timer, `lastState`, `lastSentAt` | the receipts, the bridge's send and readiness, the session context | start and stop polling, report, forget the last report |
| `createBridge` | the child state, readiness, respawn timer, backoff, failed starts, last stderr line, shutting down, hello fields | callbacks for ready, lost, deliver and MCP frames | start, send a frame, shut down, readiness |

`a2amxExtension` keeps the session context, `initialized`, `notifyOnce`, the start sequence and the
`pi.on` registrations, and wires the four owners. No owner takes a bag of getters and setters for
another owner's bindings, and no mutable record is shared between owners.

Wiring constraints:

- All owners are constructed before anything starts. Receipts and state reports call each other
  synchronously and reentrantly, so one side gets a lazy callback.
- Receipt expiry is one operation of the receipts with two steps inside (F02); its policy does not
  move into the reports.
- Reports read the current session context: a second main `session_start` replaces it even though
  `initialized` stops the rest. A delivery gets `idle` read at delivery time. `pi` methods are looked
  up when called, not captured.
- Tool registration gets `pi` and `notifyOnce`.
- The bridge gets `notifyOnce` and separate callbacks for what differs: spawned (forget the last
  report), ready, lost by refusal (keeps late entries), lost by error or close (clears them) and shut
  down (clears them). One `lost()` for all of them, or a send gated on readiness, changes behavior.
- The hello fields are taken once and reused on every respawn.

## 3. Behavior that must not change

1. `deliver` is ignored outside the main session (the stored context's kind, checked at delivery).
   If `sendUserMessage` throws: clear the delivering flag, drop deferred texts that match no queued
   envelope, send `nack` with at most 200 UTF-16 units of reason, then drain. Success does, in this
   order: queue, `ack`, forced state report, clear the delivering flag, drain.
2. An ended message that is not the head's envelope takes a matching late entry first (the first
   still valid one), also during a delivery. A text equal to the head goes to the head, not to a late
   entry. While delivering it is only recorded, when it equals the head's envelope or, with an empty
   queue, the envelope in flight. A drain takes one matching deferred text per head, sends the
   receipt and then an unforced report for each, and does not recurse.
3. Only the current head is marked as seen pending, also on a forced report during a delivery. While
   delivering or while the host has pending messages nothing expires. Otherwise one head seen pending
   is dropped, then heads are dropped while `now - at > 120000` (strict), draining after each drop,
   with the same `now`; the head is read again after each drain.
4. A late entry matches while `now - droppedAt < 120000` and is pruned at `>=`, at the start of every
   report attempt, also when nothing can be reported.
5. A bridge error, a bridge close and a main-session `session_shutdown` clear the late list only.
   A refusal keeps it. The queue and deferred receipts survive a respawn.
6. A report needs a ready, current bridge and no delivery running unless forced; force overrides only
   those suppressions (unchanged state and running delivery), not readiness. An unchanged state is
   resent at `>= 30000` ms. The report is remembered only when the write succeeds. `ready` resets the
   failure count and backoff, starts one 500 ms poll and forces a report; ready, spawn and close
   forget the last report.
7. A current bridge may be not ready (after a refusal an `ack` can still be written). A child with a
   process error accepts no frames or further errors, but its close still finishes it and retries. The
   first close marks it finished and keeps its last stderr line before checking it is current.
8. Bridge lost (refusal, error, close, shutdown) stops polling and rejects pending tool calls.
9. Backoff, the failed-start count and notice (a successful spawn alone does not reset them), refusal
   notices, the environment check, the order of `session_start` (environment, hello fields, tools,
   spawn), a failed start staying `initialized`, request ids continuing across respawns, a call being
   recorded as pending before its frame is written, its timer being cleared, and shutdown cancelling
   a scheduled respawn all stay. No message text changes.

## 4. Tests first

Before changing the source, name for each rule and half-rule of §3 the existing test that holds it.
For each one with none that the public seam can observe, add a named test to
`state_owners.test.mjs` and show it passing on the unchanged source. A rule the seam cannot observe
is not given a test that only appears to hold it: the developer states why, and the architect checks
it by reading and records it in `docs/verification-debt.md`.

Notes for the tests: advancing mocked timers runs the poll, which prunes late entries before a
boundary is reached, so a boundary test moves `Date` without firing timers and then ends a message.
`docs/verification-debt.md` records that the pending-call mutant failed and then hung: bound each run.

## 5. Mutants (scratch copy, isolated from the checkout)

Swap `ack` and the forced report; clear the delivering flag before the report; `>` to `>=` at the
queue expiry; `<` to `<=` for a late match; late before head for the same text; clear the queue on
close; keep late entries on error; clear them on refusal; skip pruning when the bridge is not ready;
report during a delivery without force; handle a stale child's frame; not rejecting pending calls on
close; not stopping the poll on refusal; drop every stale head first and drain once afterwards; expire
while delivering; keep the first session context. Each survivor is named and classified.

## 6. Acceptance

- `A2AMX_REQUIRE_NODE=1 cargo test --test omp_extension`, then `cargo test`, clippy and fmt.
- `cs check` reports no finding on `extension/omp.ts` and on the new test file.
- The architect's CodeScene compare removes exactly F01, F02 and F03 and adds none.
- Existing test files are unchanged.
- Judged by reading (architect): each owner's bindings are private to it and the shape of §2 holds.

## 7. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| The installed file is the source with only the tool schemas replaced | `src/omp.rs` `render_extension` | read |
| The coverage report maps the rendered file to `extension/omp.ts` by line | `tests/omp_extension.rs` `map_lcov_to_the_extension_source` | read |
| The file has exactly these three findings | `cs check extension/omp.ts` | probed |
| §3 describes the current code | `extension/omp.ts` | read |
| A second main `session_start` replaces the context before the `initialized` guard | `extension/omp.ts:625-629` | read |
| The baseline wrapper passes with Node required | `A2AMX_REQUIRE_NODE=1 cargo test --test omp_extension` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity Gemini Helium
(Medium), one model; tester OMP opencode-go/deepseek-v4.1-flash (high). BLOCKED/amend cycles: 0.

| found at | by | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | §4 asked tests for effects no test can see; wiring constraints, some rules and mutants were missing | fixed before lock |
| implementation | architect | six mutants were counted as killed on a run timeout | a timeout is not a kill; the tester reran them |
| implementation | developer | a CodeScene finding on the new test file was first called a parser artifact; CodeScene adds up the parameters of nested callbacks | test split in two |
| tester pass | tester | the tool registration had moved before the hello fields were computed | old order restored |
| tester pass | tester | the state report read the session context once; the old code read it at each use | old reads restored |
| tester pass | tester | five observable rules on the delivery path had surviving mutants (poll stop on refusal, one stale head at a time, force and readiness, tool calls after and during refusal); two had been called unobservable | five tests |
| tester pass | tester | one test name claimed a guard it did not pin | renamed |
| tester pass | tester | not rejecting pending calls on close only failed by test timeout | a test with a bounded wait (architect) |
| before the push | Sonar | four new tests had no explicit assertion, and copied helpers put new-line duplication at 3.9 % | Amendment 1 (test code only) |
| tester pass | tester | full suite: `confine::reset_through_a_session_token_keeps_the_confinement_of_the_target` failed under load with `screen not ready`, passed alone | not part of this change; fixed separately |
| architect review | architect | no test saw a second main `session_start` registering the tools again, or `session_shutdown` while the stored context is not main | one assertion and one test (architect); both mutants then fail |
| architect review | architect | the developer deleted the whole spec scratch folder, with the tester's plan in it, before the architect had read the plan | recorded; the tester's report carries the results |

Surviving mutants: keeping late entries on a bridge error is equivalent (the close that follows
clears them); handling a stale child frame has no seam, and not clearing the respawn timer on
shutdown is unobservable through the public seam (both in the debt ledger). Design tag: engineering
(four owners for state that was shared by about 20 bindings; the two CodeScene methods alone could
have been split without it).


## Amendment 1: the new tests pass the Sonar gate

The pre-push scan failed on the new test file: four tests with no explicit assertion (S2699) and
3.9 % duplicated new lines. Test code only; `extension/omp.ts` does not change.

**Scope added:** `tests/omp_extension/harness.mjs` and, only to import what moves there,
`tests/omp_extension/lifecycle_tools.test.mjs`.

- The `connected` and `ready` helpers, copied from `lifecycle_tools.test.mjs`, move to `harness.mjs`
  and both files import them. Their behavior does not change.
- The two tests that watch a pending tool call (on refusal and on close) share one helper for it
  in `state_owners.test.mjs`.
- The four tests that only await a frame assert on what they received.

**Acceptance:** the same test names and count pass; `A2AMX_REQUIRE_NODE=1 cargo test --test
omp_extension` passes; `cs check` reports nothing on the three `.mjs` files; no existing assertion
changes.
