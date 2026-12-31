# Spec 3j246: a test deadline that only guards against a hang is generous

## 0. Status

LOCKED. Scope: test code only: `tests/**` and `src/**/tests.rs`. Does not touch: production code,
`docs/backlog.md`, `AGENTS.md`. Main checkout, branch `develop`. Context
`a2amx-hang-guards-3j246`.

## 1. Why

Many tests wait for an event under a deadline of 1 to 5 s. The deadline is not what the test
checks: it only turns a hang into a failure. On a loaded shared machine the event can be late
and the test fails with "deadline elapsed" (backlog I35 records such failures without a proven
cause). A longer guard changes nothing about what passes a correct run; it only delays the
report of a real hang.

Rejected: a shared multiplier or environment switch (more machinery, and every site still needs
the same classification); fixing one test each time it fails (the class stays).

## 2. The rule

A **hang guard** is a deadline whose expiry can only fail the test: `timeout`, `timeout_at`,
`recv_timeout`, `set_read_timeout`, an `Instant::now() + d` polling loop, a helper's `Duration`
argument, on one line or several.

Decide every site with one question: **is there a slower or wrong run that the current bound
fails and a 30 s bound would let pass?** If there is, or you cannot tell, keep the bound.
Otherwise a hang guard below 10 s becomes 30 s.

Such a run exists, among others, when:

1. **Expiry is an accepted result.** The test asserts that nothing arrives, drains until silence,
   or otherwise uses the timeout result (`is_err()`, `while let Ok(..)`).
2. **The bound is the check.** The test means "immediately", "within a tick" or "faster than X",
   or pairs the deadline with a poll or an elapsed assertion of the same length.
3. **Another timer or event lies between the bound and 30 s** that lets the awaited thing happen
   by a different path: a production timeout or retry (10 s ACK and graceful exit, 5 s probe,
   4 s hook, 20 s OMP usage, the HUP to KILL step), or a fake that closes, answers or gives up by
   itself (a fake that drops its socket after 2 s makes the client reconnect, which can satisfy
   a reconnect assertion).

And it is not a test deadline at all when it is a value handed to production code
(`config.request_timeout`, heartbeat and reconnect settings, notice intervals), a sleep, a
fake's delay, a clock value in a pure test (`t0 + d`) or an elapsed-time assertion.

A helper whose deadline is shared is classified over all its callers: if one needs the current
bound, it stays. A guard around several production ticks in a row (for example three delivery
prepare calls, one tick each) is still a hang guard and is widened.

Only the duration changes. No helper, constant, assertion or control flow is added, moved or
renamed. A constant that already names a wait may change its value.

## 3. Out of scope

Elapsed-time assertions and their margins; production timeouts; rewriting waits; new helpers.

## 4. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. `git diff -U0` shows only duration changes (and rustfmt's rewrapping of those lines).
3. The developer's report lists every deadline below 10 s that was kept although it looks like a
   hang guard, with file, line and which of the three reasons.
4. Tester: for each widened site, answer §2's question by reading the test, its fake and the
   production path; a site with a slower passing run is a finding. Then, in a scratch copy, for
   three widened sites in different files make the awaited event never happen and see the test
   fail at that deadline, with an outer `timeout` well above 30 s.
5. Architect: CodeScene scan of `HEAD` and of the index, `compare`, adds no finding.

## 5. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| About a hundred `timeout`-like sites use 1-5 s or milliseconds | `rg` over `tests` and `src/*/tests.rs` | read (search output); nested `tests.rs` such as `src/session/exit/tests.rs` count |
| Widening cannot make a correct run fail; it can let a wrong run pass when another timer or event sits in the gap | §2 | read (consultant sampled two reconnect tests); not probed |
| Production timeouts that can sit between a bound and 30 s exist | `src/delivery.rs` `ACK_TIMEOUT`, `src/session/exit.rs` `GRACEFUL_TIMEOUT`, `src/confine/bwrap.rs` `PROBE_TIMEOUT`, `src/hook.rs` `HOOK_TIMEOUT`, `src/daemon/omp_usage.rs` | read (constant search) |
| Short guards caused the past "deadline elapsed" failures | backlog I35 | not verified |

## Amendment 1 (acceptance)

A failure message that names the old duration is updated with it (§2 allowed only durations).
Two kept sites are hang guards and are widened: the fake's `close_gateway` wait and the
`done_rx` wait in `tests/mcp/transport_retry.rs` (a longer wait only holds the first stream
longer). The daemon-start lock retry budget in `tests/common/mod.rs` stays at 5 s: a longer one
would let a lock that is held for many seconds pass. The shared Slack `next_event` helper stays
at 2 s: some callers have a fake that reconnects by itself.

`tests/daemon/serve_protocol.rs`'s wait on a silent connection stays at 7 s: it is the check on
the daemon's 5 s hello timeout.

§2's question means a behavior the test claims to check, or a different path to the awaited
event. Every guard also bounds total duration by accident; widening gives that up, so an
absurdly slow backoff or retry that no assertion names would now pass. The pacing tests
(capped backoff, growing identify gaps, Slack backoff) keep their own lower-bound and relative
assertions unchanged.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (model not stated); developer Gemini Helium
(Medium), single slot; tester `opencode-go/deepseek-v4.1-flash`, single model.
BLOCKED/amend cycles: 0 (one amendment at acceptance).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The rule's production-timer test missed fakes that close or answer by themselves, immediate and tick checks, and shared helpers | §2 rewritten around the slower-passing-run question |
| Tester pass | tester | The wait on a silent connection was widened past the 5 s hello timeout it checks (missed by developer and by the tester's first report) | Restored to 7 s |
| Tester pass | tester | Four failure messages still named the old duration | Updated |
| Tester pass | tester | Two hang guards were kept | Widened |
| Tester pass | tester | §2's question, read literally, forbids any widening of a pacing test | Amendment 1 defines it; the pacing tests stay widened |

Result: 120 waits widened. Full `cargo test` by the developer: 2426 passed, 0 failed, 3 ignored.
After the last edits the architect ran the bridge, daemon, mcp, discord and slack test binaries,
daemon again after the 7 s restore, clippy and fmt. Mutants: delivery submit outcome, exit waiter
notification and `exit_code` (tester), exit waiter notification again (architect), each failing
at a widened deadline. CodeScene 98 before and after, nothing added. All changes engineering.
