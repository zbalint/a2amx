# Spec 3j164: the OMP extension's functions split by responsibility

## 0. Status

LOCKED. Context `a2amx-3j164-2026-12-22`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `330aec7`. Scan baseline: `target/scratch/cand-3j163` (270 findings, 18 of them in `extension/omp.ts`). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `extension/omp.ts`, `docs/codescene-triage.md`. Not the tests.

## 1. Why

Group C of `docs/codescene-triage.md`: one file, 18 findings. `reportState` expires receipts, builds the state, compares it and sends it (cc 31); the refusal, error, close and shutdown paths each repeat the same stop-polling and reject-calls pair. Behavior-preserving: no frame, notice text, timing or ordering changes. A bug found is reported, not fixed here.

## 2. Target shape

The file stays one file (`src/omp.rs` embeds and installs it). Line 5 (`const TOOLS = [/* a2amx:tools */];`) stays line 5. State stays in the closure of `a2amxExtension`; no class, no factory, no state object passed around. Names are binding, bodies are the developer's.

Module level (outside the closure, pure):

- `isAgentPrompt(message)`: the role and attribution test of `receiptText`. `receiptText(message)` uses it and `joinedTextParts(content)` (the loop over `type: "text"` parts).
- `missingApis(pi, sessionContext)`: moves out of the closure; a list of `[name, value]` pairs filtered to the non-functions, same names in the same order.
- `errorTail(error)`: `String(error?.message ?? error).slice(-2048)`, replacing its five copies (the nack reason keeps its own first 200 characters, and `String(frame.reason ?? "")` stays ahead of the refusal flags).
- `missingEnvironmentName(environment)`: the first of `A2AMX_BIN`, `A2AMX_ADDR`, `A2AMX_TOKEN` that is not a non-empty string, else `undefined`.
- `refusalNotice(reason)`: `[key, message]` for every refusal except the duplicate attachment (`protocol_mismatch`, `missing_apis: ` prefix, `session is not an omp session`, else `refused:<reason>` with the reason). Texts byte for byte.
- `sameState(a, b)`: equal `idle`, `pending`, `draft`, `queue`, `host_pending`, `provider`.

In the closure:

- `stopBridgeWork()`: `stopPoll(); rejectPendingCalls();`, used by the refusal path, `recordBridgeError`, `finishBridge` and `shutdown`. The flag and list resets (`bridgeReady`, `lastState`, `late.length = 0`) stay inline, in today's order, ahead of the call.
- `handleRefused(state, reason)`: one branch for the flag (duplicate attachment sets `state.retryOnClose`, every other reason `state.final`), then `bridgeReady = false`, `stopBridgeWork()`, and `notifyOnce(...refusalNotice(reason))` for final refusals only.
- `handleReady(state)`: the body of the `ready` branch. `handleBridgeFrame` keeps the guards and dispatches on the four types.
- `takeLateReceipt(text)`: finds, removes, sends and reports a late receipt; returns whether it did. `handleReceiptText` keeps: null guard; late receipt only when the text is not the FIFO head; while delivering, defer only the expected envelope (`fifo[0].envelope` when the FIFO is not empty, else `delivering.envelope`, chosen by the length test, never a nullish fallback); else confirm the head. A late match wins only off the head.
- `expireReceipts(now, hasPending)`: the `sawPending` mark, the pending-gone drop and the 120 s drop, in today's order, each drop still calling `dropHeadForLateReceipt` (it drains deferred receipts synchronously and can report recursively). Pruning `late` stays at the top of `reportState`, before the readiness check: it runs even when nothing is sent. Name it `pruneLate(now)`; it keeps `>= 120000`, the head drop keeps `> 120000`.
- `currentValue(idle, hasPending)`: builds the state object, including the guarded `provider` read with its comment.
- `reportState(force)`: prune; guards; `ctx.isIdle()` then `ctx.hasPendingMessages()`; expire; build; return when not forced, `lastState` is set, `sameState` and younger than `KEEPALIVE_MS`; send; remember only after a successful send.
- `canSpawn()`: `!shuttingDown && respawnTimer === null && bridge === null`, used by `scheduleRespawn` and `spawnBridge`.
- `endBridge(state)`: the `stdin.end()` and delayed-kill part of `shutdown`; the delayed kill is scheduled even when `end()` throws.
- The `session_start` handler keeps the main-session and `initialized` checks and calls `missingEnvironmentName`.

A finding left after this shape is reported, not chased with further splits.

## 3. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| The extension has 18 findings, all function-level but one file-level complexity | `cs check extension/omp.ts` | probed |
| `render_extension` only replaces the tools placeholder | `src/omp.rs:17` | read |
| `late` is pruned even when the bridge is not ready or a delivery is in progress | `reportState` | read |
| In the refusal branches the order is flag, `bridgeReady`, poll, pending calls, notice (the retry reason has no notice) | `handleBridgeFrame` | read |
| The FIFO-head conditional in the delivering branch equals "text is the expected envelope" | `handleReceiptText` | read |

## 4. Verification (tester)

Behavior is pinned by the 17 tests in `tests/omp_extension/`. Mutants in a scratch snapshot, none re-executing the binary: each extracted function altered once (a swapped condition in `isAgentPrompt`, a dropped key in `sameState`, `pruneLate` moved below the guards, a wrong `refusalNotice` key, `stopBridgeWork` without `rejectPendingCalls`, the expected envelope taken from `delivering` first, `canSpawn` without the `respawnTimer` check). Each survivor is classified; a gap goes to `docs/verification-debt.md` (architect).

## 5. Acceptance

- `A2AMX_REQUIRE_NODE=1 cargo test --test omp_extension --test omp_wiring` passes (load nvm first: `. ~/.nvm/nvm.sh`); clippy `--all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean.
- No test file changes; no new suppression.
- Architect: scan of the staged tree against `cand-3j163`: no row added; `extension/omp.ts` rows drop. Group C in `docs/codescene-triage.md` is updated in the implementation commit.

## Amendment 1 (the conditions that are still inline)

The section 2 shape leaves 11 of the 18 rows (probed on the developer's diff): my shape moved code but left the repeated and unnamed conditions. Added, behavior unchanged:

- `expireReceipts`: after the `sawPending` mark, `if (delivering || hasPending) return;` once; then `if (fifo[0]?.sawPending) drop` and `while (fifo.length > 0 && now - fifo[0].at > 120000) drop`. Equivalent because nothing reachable from a drop sets `delivering` synchronously and `hasPending` is a parameter.
- `deferReceipt(text)`: the delivering branch of `handleReceiptText` (choose the expected envelope, push on match).
- `canReport(state, force)`: `bridgeReady`, current bridge, and not delivering unless forced.
- `isUnchanged(value, now)`: `lastState` set, `sameState`, younger than `KEEPALIVE_MS`. `reportState` returns when `!force && isUnchanged(value, now)`.
- `handleBridgeFrame` guard: `typeof frame?.type !== "string"` replaces the `!frame ||` pair.
- Module level `lastStderrTail(buffer)` (the last line of the tail text, as today) and `wantsRespawn(state, code, signal)`, used by `finishBridge`.

Anything still flagged after this is reported, not split further.

## Amendment 2 (a regression in the refusal path, and tests for the gaps)

**F1 (tester).** `handleRefused` notifies on `state.final`, which persists. A final refusal followed by the duplicate-attachment refusal on the same bridge raises a second notice; the base code did not. The section 2 words "for final refusals only" mean the refusal being handled: decide by the current reason, never by the flag. The section 2 sentence on resets being ahead of the call does not apply to `shutdown`, where `bridgeReady = false` stays after the call, as before.

**Tests.** The scope now also includes `tests/omp_extension/` (`*.test.mjs`, and `harness.mjs` or `fake_bridge.mjs` only where a test needs a seam). One named test each, none grown into an existing test:

1. A final refusal, then a duplicate-attachment refusal on the same bridge: one notice.
2. Two different final refusals on one bridge: two notices (the keys differ).
3. A receipt that arrives during a delivery while another envelope heads the FIFO.
4. No head is dropped while the host has pending messages.
5. A `null` or typeless frame is ignored.
6. The cannot-reach-daemon notice carries the last line of multi-line stderr with a trailing newline.
7. A clean exit (code 0) after a duplicate-attachment refusal respawns.

Characterization: every new test must also pass against the base extension (`git show 330aec7:extension/omp.ts`, rendered into a scratch file and run through `A2AMX_TEST_EXTENSION`), and test 1 must fail against the current diff before the fix. A case that cannot be reached through the harness is reported, not forced. The two deliveries in tests 3 and 4 need the same-stream barrier the other tests use; never assert absence after a sleep.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated; its session was not reset, `draft_present`); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash. BLOCKED cycles: 0; amendments: 2.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | A `disconnect()` helper could not keep the order of the resets; there are five copies of the error tail, not four | Draft amended before lock |
| Architect review | architect (`cs check`) | The first target shape moved code but left repeated and unnamed conditions (11 rows) | Amendment 1 |
| Tester pass | tester | Regression: a duplicate-attachment refusal after a final one notified twice (`state.final` persists). Missed by the developer and by the architect's diff read; the spec wording invited it | Amendment 2: fixed, with a test shown failing first |
| Tester pass | tester | Surviving mutants on paths no test reached (refusal keys, receipt during delivery, pending host, malformed frame, stderr line, clean-exit retry) | Amendment 2 tests; the architect killed each |
| Tester pass | tester | The spec sentence about reset order was wrong for `shutdown` | Amendment 2 |
| Architect review | architect | Two new tests asserted absence after a sleep and added two duplication rows | Replaced by one helper with an ack barrier |
| Pre-push Sonar gate | Sonar | The moved stderr-tail regex counted as new code (`typescript:S8786`, super-linear backtracking); the developer, tester and architect did not see it | Architect replaced it with a loop, compared against the regex on random inputs; no separate review |

Mutants (scratch copies): tester, the section 4 list and the Amendment 1 helpers; architect, after the new tests, killed F1, both refusal-key mutants, S6, A1, A5, A6 and A7a. Equivalent or unobservable: `pruneLate` moved below the guards, a renamed but still unique refusal key, `canSpawn` without the timer check. The one harness gap is in `docs/verification-debt.md`. No second tester pass after Amendment 2.

CodeScene: 270 to 255, none added; `extension/omp.ts` 18 to 3, the rest accepted. `engineering`: named predicates and helpers, one refusal path. `cs-driven`: `deferReceipt` and `lastStderrTail`.
