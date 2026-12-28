# Spec 3j227: pin the bot hour window key, the reset exclusion match and the attach quota

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.
Scope: one new named test in each of `tests/human_inbound/bot_inbound.rs`, `tests/team/plan.rs`
and `tests/daemon/status_reporting/attach_frames.rs`. Does not touch `src/`, existing tests,
helpers, `AGENTS.md` or `CHANGELOG.md`. The architect removes four rows of
`docs/verification-debt.md` at acceptance: the three these tests close (bot hour window, reset
`except` list, attach status quota), and the session token on AdminOrSession requests row,
which existing tests already close (§3). The bot hour row's other half, uppercase bot names, is
pinned by `tests/messaging/limits_and_envelopes.rs` since spec 3j226. The chat length limit row
stays open.
Seams: the gateway's `bot_inbound` request, `team::reset_targets`, and the attach status frame.

## 1. Why

Three one-line mutants survive the whole suite: a bot's hourly limit counted per recipient,
`reset --except` matching names by prefix, and the attach status frame dropping the session's
quota.

## 2. New tests

- `bot_inbound.rs`, `bot_hour_budget_is_shared_across_sessions`: limits
  `bot_inbound_per_minute: 10`, `bot_inbound_per_hour: 1`; two targets; the bot `assistant` sends
  to the first (accepted) and then to the second, refused. Assert the second response with
  `matches!` on `Response::Failed` with `code::RATE_LIMITED`, so a wrong acceptance fails on that
  assertion and not inside `failed_code`. Set up and pair once, without copying the minute-window
  test wholesale. The file's tests skip silently without `bwrap`; M1 must be seen to run.
- `plan.rs`, `reset_targets_match_an_exclusion_exactly_not_by_prefix`: wanted `["dev"]`, existing
  one running, unattached session `dev`, `except: ["d"]`; the result is one target `dev` with
  `ResetState::Reset`.
- `attach_frames.rs`, `attach_status_reports_the_quota_a_session_reported`: a
  `Harness::Claude` session from `common::new_agent` (name `agent-review`, `Deliver::Hold`); with
  that session's token send `Request::ReportQuota` with `five_hour`
  `{ left: 77, resets_at: now + 3600 }` and `weekly: None`, expect `Response::Ok`; then
  `attach_status` and assert `info.quota` is
  `Some(QuotaInfo { five_hour_left: Some(77), weekly_left: None, limit_reached: false })`.

## 3. Claims about existing code

| claim | file:line or test | verified how |
| --- | --- | --- |
| the bot hour key does not include the recipient | `src/daemon/admission.rs:252-270` | read |
| `except` is matched exactly | `src/team.rs:197-205` | read |
| quota reports are stored only for Claude and Agy; other harnesses answer `Ok` and keep nothing | `src/daemon/reports.rs:79-113` | read |
| the status frame carries `session_quota` | `src/daemon/attach.rs:105`, `src/daemon/views.rs:317-336` | read; that a Claude `new_agent` session with an empty screen shows the report is for the developer's run to confirm |
| the three mutants survive the whole suite | scratch run of each, 75 suites, 2026-12-28 | probed (the reset run had one unrelated failure in `session::exit`) |
| dropping `Role::Session(_)` from the AdminOrSession arm fails broker tests (`agy::..`); `tests/broker/quota.rs:24-66` sends such a request with a session token | scratch mutant | probed |

## 4. Out of scope

Production code; other ledger rows; changing existing tests or helpers; the `session::exit`
failure seen once under load.

## 5. Acceptance

1. All three tests pass on the current code (contract tests).
2. `cargo test --test human_inbound`, `cargo test --test team`, `cargo test --test daemon`,
   `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. Scratch snapshot only, bounded as `AGENTS.md` says; no mutant touches a re-exec path. Each
   fails its named test on the asserted value:
   - M1: `admission.rs` hour key includes the recipient.
   - M2: `reset_targets` excludes a name that starts with an `except` entry.
   - M3: `attachment_status` sends `quota: None`.
4. `scripts/codescene-count.sh compare` of `origin/develop` against the staged tree shows no added
   finding.

## Amendment 1: the exclusion test rejects suffix and case matching too

The tester's mutants survive the second test: `except` matched with `ends_with`, and with
`eq_ignore_ascii_case`. In §2 the test's `except` becomes `["d", "ev", "DEV"]` (a prefix, a
suffix and a case variant of `dev`), it is renamed
`reset_targets_exclude_only_the_exact_name`, and the expected result is unchanged. The current
code yields it (`src/team.rs:197-205`, read). The diff's own test is replaced in place. Scratch
mutants, one at a time, each fails this test: a name is excluded if any entry `e` satisfies
`name.starts_with(e)`, then `name.ends_with(e)`, then `name.eq_ignore_ascii_case(e)`.

## Amendment 2: the hour key is pinned in the existing hour test

A new test beside `bot_budget_is_shared_across_sessions` adds two CodeScene Code Duplication
findings to `tests/human_inbound/bot_inbound.rs` (lines 99 and 125), as a copy and also when both
share a helper (scans of both shapes). §2's first test and its §5 name are withdrawn. Instead
`bot_hour_window_isolates_bots` is renamed `bot_hour_window_spans_sessions_and_isolates_bots`,
adds a second `RemoteMode::Both` target, `hour-iso-other`, and sends the third message of bot
`assistant` (refused, `code::RATE_LIMITED`) to that target instead of the first. The rest of the
test is unchanged. The refusal is still read with `failed_code`, which panics on an acceptance;
this replaces §2's `matches!` requirement. It is tagged `cs-driven`.

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium).
Tester: OMP, opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0. All changes are
tests only and `engineering`, except the hour test consolidation of Amendment 2 (`cs-driven`; the
coverage it adds is `engineering`).

| stage | found by | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the chat length limit row was listed as closed, but the failing test only trips its own precondition and a limit of 1998 passes | row stays open |
| draft review | consultant | a wrong acceptance in the hour test would have failed inside `failed_code`, not on an assertion | assertion shape fixed in §2; superseded by Amendment 2 |
| tester pass | tester | `except` matched by suffix or ignoring case survives | Amendment 1; the architect applied it and ran the mutants |
| tester pass | tester | the hour window shortened to 60 s survives | already a `no seam` row (`bot_inbound` window durations); stays |
| architect review | architect (CodeScene compare) | the new hour test added two Code Duplication findings; the developer and both earlier reviews had not measured it | Amendment 2: the existing hour test is extended; `cs-driven` |
| Amendment 2 review | consultant | the record still said every change was `engineering`; the extended test no longer sends a third message to the first target, which no plausible mutant exploits | record corrected; no test added |
