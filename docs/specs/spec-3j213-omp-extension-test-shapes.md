# Spec 3j213: one behaviour per receipt test, one cleanup rule in the harness teardown

## 0. Status

LOCKED. Base `0b076d9`, branch `develop`, main checkout. Context
`a2amx-codescene-triage-2026-12-22`.

Scope: `tests/omp_extension/delivery_receipts.test.mjs` and `tests/omp_extension/harness.mjs`.
Does not touch `src/`, any Rust file, `docs/`, `CHANGELOG.md` or `AGENTS.md` (which carries an
uncommitted change of the owner's). The ledger and debt rows are the architect's, at acceptance.

## 1. Why

`9 receipts are FIFO, out-of-order events are forgotten, and sync events defer` holds two
scenarios that share nothing: each starts its own server and extension and registers its own
teardown. A failure in the first hides the second. `teardown` in the harness repeats "run this
step, remember the first error, carry on" four times in two spellings.

## 2. `delivery_receipts.test.mjs`

Split test 9 at the line `const syncServer = await startServer();` (line 105):

- `9 receipts are FIFO and out-of-order events are forgotten`: the first scenario, unchanged.
- `synchronous message_end during delivery defers receipt until after ack`: the second
  scenario, unchanged, including its `t.after`.

The scenario bodies keep every statement in order. One assertion is strengthened: in the second
scenario `await deliver(syncServer, ...)` becomes
`assert.deepEqual(await deliver(syncServer, ...), { type: "ack", id: "sync" })`. Today its ordering
assertion also passes when there is no `ack` frame at all (`findIndex` gives -1).

Splitting also means the second extension starts after the first is torn down, instead of while
both bridges are live. No assertion depends on the overlap.

## 3. `harness.mjs`, `startExtension().teardown`

A local `const runCleanup = async (step)` inside `teardown` awaits `step()` and on a throw does
`failure ??= error`. It runs, in the order of today: `session_shutdown`; `waitForBridgeExit`
only when `server.connections.length` is non-zero; `mockTimersReset`; `server.shutdown`.

Kept as today: every step runs even when an earlier one threw; the first error is the one
rethrown; restoring the environment and removing `pidDir` stay outside `runCleanup`.
`waitForBridgeExit` is called from an arrow function, so `this` stays the returned object.
One difference: the awaited wrapper adds microtask boundaries between the steps. The calls stay
sequential; no exact timing is promised. The final `if (failure) throw failure` is unchanged.

## 4. Coverage

No committed test pins the error precedence of `teardown`; it is test support code. The
developer checks it with a scratch probe in a scratch copy: two steps throw different errors
after doing their real work, the probe shows both fired and cleanup completed, and the first
message is the one rethrown. The architect records it in
`docs/verification-debt.md`.

## 5. Out of scope

`tests/gateway_bots.rs` and `tests/slack/watch.rs` String Heavy Function Arguments stay open:
the remaining strings are inputs and expected literals. Renumbering test titles. Other
duplication in the harness.

## 6. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.
- `A2AMX_REQUIRE_NODE=1 cargo test --test omp_extension -- --nocapture`: Node reports
  `# fail 0`, and `# pass` is one higher than on the base (27 to 28).
- Test titles: the base list with test 9's title replaced by the two in §2.
- `cs check`: `delivery_receipts.test.mjs` loses Overall Code Complexity, `harness.mjs` loses
  Complex Method on `teardown`; no new finding.
- Mutants, scratch copy only: in the scratch copy of the extension, answering the synchronous
  delivery with `nack` in place of `ack` fails the new synchronous test (on the base it passes
  test 9); the §4 probe passes on the change and fails with `??=` replaced by `=`.

## 7. Claims

| claim | where | how |
| --- | --- | --- |
| the two scenarios share no variable | `delivery_receipts.test.mjs:82-118` | read |
| the split and the `runCleanup` shape clear both findings and add none | `target/scratch/3j213-trial/diffs/` | probed (developer, `cs check`) |
| 28 Node tests pass after the change | same trial | probed |
| `teardown` order and first-error rule | `harness.mjs:176-193` | read |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), no advisor stated; tester opencode-go/deepseek-v4.1-flash
(OMP). BLOCKED cycles: 0. Both changes are tagged `engineering` by the consultant. CodeScene 124
to 122, no new finding. Architect mutant: the extension no longer defers a synchronous receipt,
killed by the new synchronous test. Surviving mutants: the two teardown mutants in
`docs/verification-debt.md` (gap).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the synchronous test's ordering assertion also passed with no `ack` frame | one strengthened assertion, before lock |
| draft review | consultant | "one microtask later" was false; the claim line range overran the test | wording and range corrected before lock |
| draft review | consultant | the scratch probe could pass with later steps skipped | probe requires real work and completed cleanup |
| implementation, architect review | developer, architect | `delivering_message_is_marked_daemon_stopped_on_graceful_shutdown` failed twice under load (`submitted` for `undeliverable`), outside this scope | a timing race in that test: a 600 ms delay before its shutdown request reproduces it (the paste gap is 400 ms); recorded in `docs/verification-debt.md`, gate rerun |
| tester pass | tester | the tester's four Node mutants ran under `timeout` without the process limit and count guard AGENTS.md requires | accepted: no mutant touches a re-exec path; the architect's mutant runs used the limit |
| after the push | Majel, the owner's assistant | the architect accepted the unbounded tester runs because no mutant touched a re-exec path; the AGENTS.md bound is mandatory regardless, and no compliant independent evidence existed | bounded tester replay of those four only, below |

### Bounded replay of the four tester mutants (after the push)

Tester opencode-go/deepseek-v4.1-flash (OMP), reset first; old code `608524a`, new code `e476bcd`
(the two files are unchanged since). Every run: scratch snapshot, a subshell with `ulimit -S -u` at
the thread count plus 300, `timeout --kill-after=5s 120s node --test --test-reporter=tap`, and
`pgrep -c -x a2amx` before, about once a second during and after, with the run's own process group
killed past the starting count plus 40. The guard never fired.

| mutant | run against | `ulimit -S -u` | a2amx before/peak/after | exit | tests passed/failed | outcome (as recorded) |
| --- | --- | --- | --- | --- | --- | --- |
| the extension sends `nack` while a receipt is deferred | old `delivery_receipts.test.mjs` | 371 | 1/1/1 | 0 | 7/0 | survives |
| the same | new `delivery_receipts.test.mjs` | 375 | 1/1/1 | 1 | 7/1 (the synchronous test) | killed |
| harness `failure ??= error` becomes `failure = error` | scratch teardown probe | 376 | 1/1/1 | 1 | 0/1 | probe fails |
| harness skips `server.shutdown` after an earlier failure | scratch teardown probe | 374 | 1/1/1 | 1 | 0/1 | probe fails |

The probe passed on the unmutated harness first (ulimit 376, exit 0, 1/0). One attempt was stopped
by the runner's own process-group check before any test ran and is not counted; the probe was
revised once and its baseline and third mutant repeated with the same results. The last two are
probe observations, not kills by a committed test: the debt row for the teardown stays open.
