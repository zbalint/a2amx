# Spec 3j225: pin the resume sequence after an unsequenced dispatch and the reset audit step of an exit

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.
Scope: one new named test in each of `tests/discord/gateway_session.rs` and
`tests/daemon_cli/reset_audit.rs`. Does not touch `src/`, existing tests, helpers, `AGENTS.md` or
`CHANGELOG.md`. The architect removes the two matching rows of `docs/verification-debt.md` at
acceptance.
Seams: the Discord watch over the fake gateway, and the `a2amx` command line against a started
daemon with its `log/daemon.log`.

## 1. Why

Two ledger rows name a one-line change that passes every test: a dispatch without `s` wiping the
stored sequence (the next Resume would then carry none), and the reset audit log losing the step of
a session that exits during a step.

## 2. New tests

- `tests/discord/gateway_session.rs`, beside `gateway_resume_seq_tracks_other_dispatch`:
  `gateway_resume_keeps_the_sequence_after_a_dispatch_without_one`. Call the existing
  `resume_after_dispatch(json!({"op":0,"t":"CHANNEL_CREATE","d":{}}))` (no `s`) and assert
  `resume["op"] == 6` and `resume["d"]["seq"] == 1` (the helper's `READY` is `"s":1`). No new
  fake and no helper edit.
- `tests/daemon_cli/reset_audit.rs`, `reset_audit_logs_the_step_of_a_session_that_exits`:
  `let daemon = StartedDaemon::new_root();`,
  `start_daemon_with_info_log(&daemon.home, &["--host-name", "host-a"])`, then
  `daemon.detach(&["--name", "worker", "--harness", "generic", "--no-channel"], command)` with
  `command` the raw string `printf '\033[?2004hREADY\n'; IFS= read -r _`; wait with
  `screen_contains_until(&daemon.home, &["screen", "worker"], "READY")`;
  `run(&daemon.home, &["reset", "worker"])` fails with stderr containing
  `exited: session exited during step 1 of 1`; then
  `assert_reset_attempt_logged(&daemon.home, Some("exited"), "Some((1, 1))")`.

## 3. Claims about existing code

| claim | file:line or test | verified how |
| --- | --- | --- |
| `resume_after_dispatch` sends `READY` with `"s":1`, one given dispatch, closes, and returns the second connection's handshake; a `Close(None)` keeps the session | `tests/discord/gateway_session.rs:227-283`, `src/discord/watch.rs:442-463,634-644` | read |
| `on_dispatch` stores a sequence only when the dispatch has one | `src/discord/watch.rs:475-482` | read |
| after a dispatch with an empty backlog the resume sequence follows the last sequence; Resume sends it as `d.seq` | `src/discord/watch.rs:114-118,264-267,501-503` | read |
| a generic session whose `read` returns after the step is submitted yields `exited`, `session exited during step 1 of 1` | `tests/broker/reset_steps.rs` `reset_exited_when_session_exits_during_step_settle` | read (passing test) |
| the audit line carries `sender`, `target`, `outcome`, `step` | `src/daemon.rs:133-141`, `tests/daemon_cli/reset_audit.rs:53-62` | read |
| the CLI prints a rejected reset as `<code>: <message>` | `tests/daemon_cli/reset_audit.rs:33-38` | read (the `not_ready` case); the `exited` text is for the developer's run to confirm |

## 4. Out of scope

Production code; other ledger rows; changing existing tests or helpers.

## 5. Acceptance

1. Both tests pass on the current code (contract tests).
2. `cargo test --test discord`, `cargo test --test daemon_cli`, `cargo test`,
   `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; the reset test 5 times.
3. Scratch snapshot only, bounded as `AGENTS.md` says; no mutant touches a re-exec path. Each fails
   its named test on the asserted value (M1 on `seq`, M2 on the log line), never by a timeout:
   - M1: `on_dispatch` assigns `self.connection.last_seq = sequence` unconditionally.
   - M2: the exit branch of `wait_until_ready` passes `None` as the step.
4. `scripts/codescene-count.sh compare` of `origin/develop` against the staged tree shows no added
   finding.

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium).
Tester: OMP, opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0. All changes are
`engineering` (tests only).

| stage | found by | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the Discord test would have copied a whole two-connection fake that `resume_after_dispatch` in `gateway_session.rs` already provides | test moved there, three lines, no new fake |
| draft review | consultant | the reset test could reuse `StartedDaemon` and `assert_reset_attempt_logged` | spec uses both |

The tester found nothing; its four further mutants are killed (one, a different close
classification, by the Discord helper's timeout).
