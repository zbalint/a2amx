# Spec 3j184: the OMP limit scenario checks the session's screen size

## 0. Status

LOCKED.

Scope: `tests/quota/daemon_limits.rs`, the test `list_and_list_agents_report_an_omp_limit` only. No production code, no
change to any helper, constant, other test or document by the developer.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context `a2amx-omp-screen-size-pin-3j184-2026-12-24`.
Test seam: the daemon's session summary, through the test's existing `summary` helper.

## 1. Why

The OMP quota fixtures paint row 41 of a 169x51 screen. A `status_line_session_sized` that ignores its `size` argument
and creates 80x24 sessions passes every `quota` test, because the cursor move is clamped to the last row
(`docs/verification-debt.md`). One direct assertion on the created session's size closes that. Rejected: a new test
that only creates a session to read its size back, which would restate the helper; asserting through `OMP_SCREEN`,
which would recompute the expected value with the value under test.

## 2. `tests/quota/daemon_limits.rs`

In `list_and_list_agents_report_an_omp_limit`, directly after the two sessions are created and before
`let quota = quota_of(..)`, read `summary(&mut admin, &omp).await` once and assert that its `(cols, rows)` equal the
literal `(169, 51)`.

## 3. Out of scope

The generic session in the same test, the healthy/exhausted OMP pair in the later scenario, the helpers, the fixture
scripts, the explain environment gap.

## 4. Acceptance

1. `cargo test --test quota`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. The assertion passes on the current code (a contract test, no red phase).
3. Each of these mutants of `status_line_session_sized`, in a scratch copy, fails the test: the request always uses
   `cols: 80, rows: 24`; only `rows` is `24`; only `cols` is `80`.
4. CodeScene reports no added finding (architect check). If the assertion adds one, the architect adjudicates it.

The architect removes the `status_line_session_sized` row from `docs/verification-debt.md` at acceptance.

## 5. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| `SessionSummary` carries `cols` and `rows` | `src/wire.rs:497-501` | read |
| the test file's `summary` helper returns it for an id | `tests/quota/main.rs:20-38` | read |
| the test passes today | `cargo test --test quota list_and_list_agents_report_an_omp_limit` | probed |
| ignoring `size` survives all quota tests | tester pass of spec 3j181, ledger row | recorded probe |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| tester pass | tester (deepseek) | the assertion reads the recorded size, so a PTY opened at another size survives the quota tests | older gap in production coverage, `docs/verification-debt.md` |
| architect review | architect | the first two architect mutants did not compile and their exit codes proved nothing | rerun with full paths; one caught by this test, one survives |

Checks: developer 3 mutants; tester 5 mutants and repeated runs; architect 2 mutants. Fresh `cargo fmt --check` and clippy clean, `cargo test` with `A2AMX_REQUIRE_NODE=1` 2374 passed, 0 failed, 3 ignored. CodeScene 203 to 203. Change tag: `engineering`.
