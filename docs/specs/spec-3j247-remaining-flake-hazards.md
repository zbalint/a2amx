# Spec 3j247: the remaining timing hazards of the suspected flaky tests

## 0. Status

LOCKED. Scope: `tests/codescene_count/scan.rs`, `tests/presence/main.rs`,
`tests/quota/omp_usage_daemon.rs`, `tests/gateway_background/launch.rs`, `tests/common/mod.rs`,
`tests/omp_extension/harness.mjs`, `tests/omp_extension/lifecycle_tools.test.mjs`, `tests/omp_extension/harness.test.mjs`,
`tests/attach_cli/status_and_team_line.rs`. Does not
touch: production code, `scripts/`, `tests/codescene_count/fake_cs.sh`, `docs/`, `AGENTS.md`.
Main checkout, branch `develop`. Context `a2amx-last-flakes-3j247`.
Public test seam: the existing tests; no new production seam.

## 1. Why

Backlog I35 still lists suspected and not-run flaky tests. Reading them shows hazards that spec
3j246 did not cover: polling loops counted in iterations, limits in the Node harness, fixed
sleeps before an assertion that something arrived, and one read of a file that may be half
written. None is shown to have caused a recorded failure.

## 2. `tests/codescene_count/scan.rs`

`scan_killed_by_term_removes_its_work_directory_and_its_cs_child` waits until the pid file
exists. The fake writes it with `> "$FAKE_CS_PID_FILE"`, so it exists before the two lines are
in it. The loop instead reads the file each round and leaves when one read holds two newline
bytes; the pids asserted on come from that same read. Its 200 rounds of 50 ms become 600 rounds,
and running out of rounds fails the test with a message.

## 3. Polling loops counted in iterations

Each is a hang guard in spec 3j246's sense; only the round count changes, to 30 s in total:

| Where | Now | Rounds |
| --- | --- | --- |
| `tests/presence/main.rs`, the exit-code loop (100 x 20 ms) | 2 s | 1500 |
| `tests/presence/main.rs`, `poll_until` (100 x 20 ms) | 2 s | 1500 |
| `tests/quota/omp_usage_daemon.rs`, the `cleared` loop (100 x 20 ms) | 2 s | 1500 |
| `tests/gateway_background/launch.rs`, the `/proc/{pid}` loop (100 x 10 ms) | 1 s | 3000 |

All `poll_until` callers (`tests/presence/viewers.rs`) expect `true`. A round count bounds the
waits, not the time the requests take; that is accepted.

`tests/common/mod.rs`: the 10 s deadline of the foreground-daemon startup loop becomes 30 s,
with its failure message ("within 10 seconds"); the 10 s of `eventually` (near line 408) becomes
30 s and its message follows, unless a caller expects it to expire, in which case report it.

## 4. Node tests

`harness.mjs`: the 5 s limits of `waitForConnection`, `waitForBridgeExit` and the `timeout`
helper become 30 s. The helper's timer is cleared when its race settles, so a won race does not
keep Node open for 30 s. `waitForFrame` takes an optional limit, because
`harness.test.mjs` ("a connection reset ...") expects a frame wait to reject: that call passes
5000. The `{ timeout: 10000 }` budgets of the two tests in `harness.test.mjs` become 30000, the
first one 60000 (it spends 5 s on the expected rejection). Mock-clock ticks (backoff, request
expiry) stay.

`lifecycle_tools.test.mjs`, test 12: each 50 ms sleep before asserting that notifications
arrived becomes a wait, on the real clock, failing after 30 s: at least 1 for each fresh known
case; at least 1, then at least 2, in the unknown-reason loop. The exact assertions that follow
stay, as do the 700 ms and 350 ms sleeps, which assert that nothing happens. One small helper
serves all of them.

## 4a. `tests/attach_cli/status_and_team_line.rs`

`status_toggle_reattaches_to_resize_the_session` sleeps 500 ms, then asserts `attach_count == 2`.
It waits until the count is at least 2 (30 s), then keeps the 500 ms window so that a third
attach is still caught, then asserts `== 2`.

## 5. Out of scope

Production timeouts (the 5 s confinement and agy probes: a test fails on them only when a trivial
program takes longer than 5 s); tests that assert absence over a window; paused-clock waits.

## 6. Acceptance

1. `cargo test --test codescene_count --test presence --test quota --test gateway_background`,
   `cargo test --test daemon_cli --test attach_cli`, `A2AMX_REQUIRE_NODE=1 cargo test --test omp_extension`,
   `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. Tester, scratch copy, forced delays (planned, none run yet): (a) `fake_cs.sh` truncates the pid
   file, sleeps 0.3 s and then writes it (the binary is rebuilt, the script is `include_str!`ed):
   the old scan test fails, the new one passes; the failing old run skips its `kill`, so clean up
   its processes by pid; (b) in the scratch `harness.mjs`, the first known refusal notification is
   pushed 200 ms late: the old test 12 fails, the new one passes.
3. Tester, scratch copy: with that notification never pushed, test 12 fails (after 30 s).
4. Architect: CodeScene scan of `HEAD` and of the index, `compare`, adds no finding.

## 7. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| The pid file can be read empty | `fake_cs.sh` hang mode, the test's `exists()` loop | read; probed by the tester (§6.2a) |
| `scripts/codescene-count.sh` waits for `timeout`, its direct child that supervises cs, before exiting, so after a successful `child.wait()` the 300 ms sleep is not a race | `kill_scan_child` | read |
| Test 12's two positive assertions follow fixed 50 ms sleeps | `lifecycle_tools.test.mjs` | read |
| `poll_until` callers all expect `true` | `tests/presence/viewers.rs` | read (consultant) |
| One timer helper serves frame waits and shutdown; one test expects it to fire | `harness.mjs`, `harness.test.mjs` | read |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (model not reported); developer Antigravity CLI,
Gemini Helium (Medium), no advisor reported; tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | a single 30 s Node timer would have broken `harness.test.mjs`, which expects a frame wait to time out | §4: optional limit, cleared timer, file added to scope |
| Draft review | consultant | missed sites: the fixed 500 ms in the attach status test and the 10 s of `eventually` | §3 and §4a |
| Draft review | consultant | §7 claimed the scan script waits for its cs child; it waits for `timeout`, and only a successful wait counts | claim corrected |
| Tester pass | tester | test 12 asserted as soon as the count was reached, so a duplicate shortly after would pass (spec, consultant and architect read missed it) | exact assertions repeated after the absence windows |
| Tester pass | tester | the scan test leaves its processes behind if the pid check fails before `kill` (pre-existing) | left as is: failure path of a test |

Verification: §6.2a and §6.2b fail on the old tests and pass on the new ones; §6.3 fails after 30 s;
two production mutants killed. Architect rerun of §6.1 green; CodeScene 98 before and after.
