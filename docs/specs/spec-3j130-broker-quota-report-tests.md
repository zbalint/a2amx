# Spec 3j130: the broker quota-report pin is four named tests over two helpers

## 0. Status

LOCKED. Context `a2amx-broker-quota-report-3j130-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `0c2b271` (pushed, spec 3j129). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: leave it alone and do not stage it.

Scope (may edit): `tests/broker/quota.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/broker/main.rs` and every other file, `tests/statusline`, `tests/wire`, `tests/human_inbound`, `tests/broker/sessions_and_naming.rs` (they also send `ReportQuota`; not this spec).

Public test seams, unchanged: the real daemon, `Request::ReportQuota` over a session's authenticated client, `Request::List` as admin. Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j129/findings.tsv` (353 findings): `tests/broker/quota.rs:14` Large Method (152 lines) on `claude_quota_reports_are_token_scoped_and_merge_independent_windows`. The test is four behaviors in one body: (1) a Claude session's report is stored, and the report of the screen session (a Claude-harness session whose child prints `5h 11% left`, `main.rs:77-114`) overrides the quota read from its screen; (2) three malformed reports are rejected; (3) a partial report merges with the stored window and an expired window is dropped; (4) an OMP session's report is accepted but never listed (the daemon may store it, but `views.rs` reads an OMP session's quota through `omp_quota`, which ignores a stored report, so the List seam sees `None`). Each `ReportQuota` is a struct literal of 8 to 12 lines after rustfmt, which is most of the length (11 `QuotaWindow` literals).

Target: three small helpers that say what the call is or what state a test starts from, and four tests that name the behavior.

```rust
fn window(left: u8, resets_at: u64) -> Option<QuotaWindow> {
    Some(QuotaWindow { left, resets_at })
}

async fn report(
    client: &mut Client,
    five_hour: Option<QuotaWindow>,
    weekly: Option<QuotaWindow>,
) -> Response {
    client
        .request(Request::ReportQuota { five_hour, weekly })
        .await
        .unwrap()
}
```

`window` builds a `Some` window (the 11 literals all are `Some`; test-data shorthand, a `u64` passed as `left` is a compile error); a window left out is the plain `None`. `quota_for` stays as it is. `fn unix_now() -> u64` replaces `SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()` in all four tests (four callers: test 4 needs a future `first_reset` too, a `resets_at` of 0 would be filtered on read and pin nothing). The third helper is the shared prefix of tests 1 to 3: `async fn claude_session_reporting_quota(admin: &mut Client, dir: &Path, first_reset: u64) -> (String, Client)` creates `session(.., Some("agent-claude"), Harness::Claude)`, reports `window(77, first_reset), window(59, first_reset)` and asserts `Response::Ok`, returning the id and the client (3 callers, a named state, not a pass-through; the 3j127 lesson: a shared prefix is a fixture).

The four tests, each starting `let (dir, daemon) = common::start_daemon().await; let mut admin = Client::connect(dir.path()).await.unwrap();` and ending `daemon.shutdown().await.unwrap();`:

1. `a_session_quota_report_is_stored_and_overrides_the_screen_quota`: `claude_session_reporting_quota` (so the Claude report is Ok) with `first_reset = unix_now() + 3600`, its stored quota reads 77 and 59 through `quota_for`; then `screen_session` reports `window(66, first_reset), window(44, first_reset)` (Ok) and its stored quota reads 66 and 44 (different from the Claude values and from the 11 on its screen).
2. `malformed_quota_reports_are_rejected_and_leave_the_stored_quota_alone`: `claude_session_reporting_quota`; then three rejections, each `matches!(.., Response::Error { .. })`: the admin client with `None, None`; the Claude client with `window(101, first_reset), None`; the Claude client with `window(40, now + 691200 + 120), None` (a left of 40, so the unchanged read below also shows the far-future report was not stored; keep the `+ 120` margin of the race fixed in spec 3dc); then `quota_for` reads 77 and 59 still. (The old test pinned the same effect indirectly: the next merge read 77 from the first report.)
3. `a_partial_quota_report_merges_and_an_expired_window_is_dropped`: `claude_session_reporting_quota` at `first_reset`; then `None, window(55, second_reset)` (`second_reset = now + 3601`) is Ok and reads five 77, weekly 55; then `window(77, now - 1), window(59, second_reset)` is Ok and reads five `None`, weekly 59.
4. `an_omp_quota_report_is_accepted_but_never_listed`: `session(.., "agent-omp", Harness::Omp)` reports `window(20, first_reset), window(30, first_reset)` (Ok) and `quota_for` is `None`.

Alternatives rejected: a table of cases (rows would be the finding again); keeping one test and only adding `window` (still about 100 lines, one name for four behaviors); a fixture struct for daemon, admin and sessions (the daemon and admin lines are two lines per test; only the Claude prefix repeats, and the helper covers it).

## 2. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | the finding is one row `quota.rs:14`, Large Method 152 lines | `target/scratch/cand-3j129/findings.tsv` | read |
| 2 | `QuotaWindow { left: u8, resets_at: u64 }` | `src/wire.rs:146` | read |
| 3 | `quota.rs` has one test and `quota_for`; `SystemTime`, `UNIX_EPOCH` come from `main.rs` imports (`use super::*`) | `tests/broker/quota.rs`, `main.rs:10` | read |
| 4 | the file has 11 `QuotaWindow` literals, 2 per report in the claude, screen, expired and omp steps and 1 in the 101, far-future and 55 steps | `rg -c "QuotaWindow \{" tests/broker/quota.rs` | probed (11) |
| 8 | `screen_session` is a Claude-harness session (`harness: Harness::Claude`) whose child prints `5h 11% left`; an OMP session's quota is read by `omp_quota`, never from `quota_report` | `tests/broker/main.rs:77-114`, `src/daemon/views.rs:281-336` | read |
| 7 | the daemon side: `report_quota` rejects a non-session role (`session_id`), `left > 100`, and `resets_at` past now plus 8 days; stores only for `Harness::Claude` or `Harness::Agy`; `set_quota_report` overwrites only a window that is `Some`; `quota_report` filters `resets_at > now` on read | `src/daemon/reports.rs:79-113`, `src/session.rs:238-264` | read |
| 5 | the other `ReportQuota` tests are in other files and stay unchanged | `rg -l ReportQuota tests` (sessions_and_naming, human_inbound/gateway_capability, wire/requests, statusline/main) | probed |
| 6 | `tests/broker` lists 81 tests; the change makes 84 | `cargo test --test broker -- --list` | probed (81) |

## 3. Out of scope

`tests/broker/main.rs`, a shared quota helper for the other `ReportQuota` users (a later cross-suite decision), `src/` quota code.

## 4. Acceptance

- `cargo test --test broker` passes twice (84 tests, the four new names listed by `-- --list`, the old name gone); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "claude_quota_reports_are_token_scoped" tests docs` finds only specs and history (no test).
- `rg -n "#\[allow|NOSONAR|nosemgrep" tests/broker` adds nothing.
- Whole-tree scan against `target/scratch/cand-3j129`: `quota.rs:14` cleared, nothing added (promise only the Large Method; a Code Duplication row on the new tests is possible and is read and recorded, not hidden).
- Tester pass in a scratch snapshot, hand mutants in `src/` only (none touching `foreground`, `--foreground` or `current_exe`), each named with its killer: `set_quota_report` overwrites a window with `None` (merge lost); `quota_report` keeps an expired window (`resets_at > now_unix` removed); `left > 100` removed; the 8-day horizon removed; the admin report accepted (`reports.rs:85` `Err(message) => return Ok(Response::Error { message })` becomes `Err(_) => return Ok(Response::Ok)`); an OMP report listed (`views.rs:330-334` `Harness::Omp => omp_quota(..)` replaced by the reported-quota path); widening the `reports.rs:108` storage gate to OMP is expected unobservable at the List seam (old test and new alike), classified, not a survivor of the change. The same mutants run against the old test. Each converted test passes alone twice. The tester uses `ulimit -S -u` only (never plain `ulimit -u`) in the mutant subshell, deletes only paths it created this pass, and the architect's `AGENTS.md` edit stays untouched and unstaged.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0 BLOCKED, 0 amendments. One tester interim finding (below), adjudicated without an amendment.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: the draft's gate mutant (widen `reports.rs:108` to OMP) cannot be killed at the List seam, because `views.rs` reads an OMP session's quota through `omp_quota`, which ignores a stored report; the test claimed to pin "never stored" | test renamed `..._accepted_but_never_listed`, the views.rs arm made the mutant, the storage gate listed as expected unobservable |
| draft review | consultant | F2: the spec called `screen_session` harness-less; it is a Claude-harness session whose screen shows `5h 11% left` | claim and test name corrected, screen values changed to 66/44 so they cannot be confused with 77/59 |
| draft review | consultant | F3, F4, F5: `unix_now` has four callers not three; the admin mutant was not concrete; the far-future rejection used the stored value 77, so the unchanged read could not show it was not stored | counts, the exact mutant, and left 40 for the far-future report fixed before lock |
| draft review | consultant | F6: tests 1 to 3 share a 21-line prefix, likely a Code Duplication row | `claude_session_reporting_quota` fixture (3 callers) |
| tester pass | tester | M6 alone (views.rs OMP arm reads the reported quota) and M7 alone (storage gate widened) survive: two independent gates, each hides the other. My spec's mutant 6 as rewritten after the consultant review had the same blind spot (I fixed the wrong half) | adjudicated: each alone is unobservable on old and new alike; the combined M6+M7 is killed by the OMP test (new) and by the old final assertion; recorded as an architect miss in the mutant design |
| tester pass | tester | the new far-future assertion (left 40) kills a store-before-reject ordering mutant that the old test (left 77) could not see | recorded as a strengthened pin, no change |
| architect review | none | no problems found in the diff: it matches section 1 (+98/-107, 84 tests) | accepted |

Times: not measured for this spec.

Mutants (scratch copy, new tests and old test): M1 merge lost, M2 expired window kept, M3 `left > 100` removed, M4 8-day horizon removed, M5 admin error ignored: all killed by the named tests, old test also kills each. M6 alone and M7 alone: unobservable (two gates), classified, no ledger row. M6+M7 combined: killed. Store-before-reject: killed by the new test, survives the old one. Each new test passes alone twice; baseline 84 passed.

CodeScene: 353 to 352 (`quota.rs` Large Method cleared; nothing added, no duplication row on the new tests). Tags: `engineering` (four behaviors get four names; the 11 ten-line struct literals become one-line calls). Fresh checks by the architect: full `cargo test` 75 `test result: ok`, `exit=0`; clippy, fmt, `git diff --check` clean; no suppressions in `tests/broker`.
