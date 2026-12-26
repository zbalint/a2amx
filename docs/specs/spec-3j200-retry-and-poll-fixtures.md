# Spec 3j200: shared setup for the Slack retry tests and the OMP usage-poll tests

## 0. Status

LOCKED.

Scope: `tests/slack/watch/credentials.rs`, `tests/quota/omp_usage_daemon.rs`. Tests only; no `src/`
change. Main checkout, branch `develop`, base `4f8fb79`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Two Slack tests build the same server, reply script and watch, differing in the failing replies and
the delivered text. Six OMP tests build the same fake executable, daemon and session. Ledger E107,
E108, E112, E113. Rejected: a helper with a session-name parameter (no test reads the name, and three
string parameters raise a new finding).

## 2. `tests/slack/watch/credentials.rs`

`async fn event_text_after_retries(text: &str, auth_failures: Vec<HttpReply>, open_failures:
Vec<HttpReply>) -> String`: starts the acking server with one envelope carrying `text` (event
`E1`, ids and timestamp as now), serves `auth_failures`, `auth_ok`, `open_failures`, `open_ok` in
that order, and returns the first event's text. Used by
`watch_treats_ratelimited_and_server_errors_as_transient` and
`watch_retries_a_non_fatal_error_code`, each keeping its replies in order and its
`assert_eq!` on the text.

## 3. `tests/quota/omp_usage_daemon.rs`

`struct PolledFakeSession { id, admin, daemon, _daemon_dir, fake_dir }`, fields in exactly that order:
fields drop in declaration order, and after a failed assertion the daemon must be dropped before the
directories, as the locals are today. Every explicit `daemon.shutdown().await.unwrap()` stays.

 and `async fn
polled_fake_session(executable_name: &str, usage_body: &str) -> PolledFakeSession`: fake executable
in a new temp dir, started daemon, admin client, `direct_omp_session` named `agent-omp-poll`.
Used by `failed_omp_usage_poll_is_not_retried_every_check`, `omp_usage_poll_keeps_absolute_session_executable`,
`omp_usage_poll_runs_the_json_probe`, `slow_omp_usage_poll_does_not_block_list`,
`omp_usage_timeout_kills_process_group`, `omp_wrapper_named_bun_is_not_polled`. Every script,
executable name, wait, assertion and comment stays. The only changed literals are the six session
names, which become `agent-omp-poll`.

## 4. Out of scope

Other tests in the two files (the fatal-code tests keep their findings), `src/`, `tests/common`,
ledger, changelog.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test slack -- --list` and `--test quota -- --list` unchanged.
- CodeScene compare: the findings for E107, E108, E112, E113 are gone and none is added.
- The tester checks each old assertion and script is unchanged, and breaks in a scratch copy, one at
  a time, each failing the named test: a `ratelimited` reply treated as fatal (the transient test);
  `internal_error` treated as fatal (the non-fatal-code test); a failed usage poll retried on every
  check (the failed-poll test); a wrapper named `bun` polled (the bun test); the probe arguments
  changed (the JSON-probe test); the timeout not killing the process group (the timeout test).
  All six are isolated: `src/` in the scratch copy only, one named test per run, bounded and watched
  as usual; none re-executes the a2amx binary. The two Slack mutants bite in the auth phase. The
  process-group mutant leaves a `sleep 60` descendant of the fake, which ends by itself; the tester
  waits for it before deleting scratch, and allows more than 32 s for that test.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| no assertion reads the session name in the six OMP tests | `omp_usage_daemon.rs` | read by developer in trial |
| the shape clears the four rows and adds nothing | scratch trial, `cs check` | probed |
| a `ratelimited`/`internal_error` mutant at `src/slack/watch.rs:304`, a retried poll at `src/daemon/omp_usage.rs:63`, `bun` at `src/daemon.rs:151-157`, `--redact` at `omp_usage.rs:89`, group kill at `:122` | source | read by consultant, not run |
| the trial passes `quota` (60) and `slack` (97) | scratch trial | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. Both helpers are tagged `engineering` by
the consultant. Final run by the architect: 2387 passed, 0 failed, 3 ignored; fmt and clippy clean;
CodeScene 166 to 162, no new finding. All mutants caught (tester: the six of section 5; architect:
an `apps.connections.open` error made fatal, which failed both Slack retry tests).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| trial | developer | the OMP helper with a session-name parameter raised a new String Heavy finding; no test reads the name | parameter dropped before the draft |
| draft review | consultant | the fixture's field order put the directories ahead of the daemon, reversing cleanup when a test fails | fields ordered `id, admin, daemon, _daemon_dir, fake_dir` in the spec |
| tester pass | tester | restoring a mutated file with `cp -p` kept the old timestamp and cargo reused the mutant binary, so one clean rerun failed | sources touched, package rebuilt; not a finding in the diff |
