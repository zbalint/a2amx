# Spec 3j224: pin a timestamp cap, a layout error and the heartbeat interval text

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.
Scope: one new named test in each of `tests/slack/watch/events.rs`, `tests/layout.rs` and
`tests/daemon_cli/heartbeat.rs`. Does not touch `src/`, existing tests, helpers, `AGENTS.md` or
`CHANGELOG.md`. The architect removes the three matching rows of `docs/verification-debt.md` at
acceptance.
Seams: the Slack watch over the fake Socket Mode server, `a2amx::layout::Layout::ensure`, and the
`a2amx` command line against a started daemon.

## 1. Why

Three ledger rows name a one-line change that passes every test: the Slack timestamp seconds cap
moving from 11 to 10 digits, `ensure_directory` losing its not-a-directory message, and the
heartbeat body naming a wrong interval.

## 2. New tests

- `tests/slack/watch/events.rs`, `watch_accepts_an_eleven_digit_seconds_timestamp`: through
  `first_event` with `message_envelope("E1", "hi", "10000000000.000001")`;
  `event.message_id` equals `10000000000000001`.
- `tests/layout.rs`, `ensure_names_a_path_that_is_not_a_directory`: in a temp directory write a
  regular file `root`; `Layout::new(root.clone()).ensure()` is an error whose text equals
  `a2amx path is not a directory: <root>`.
- `tests/daemon_cli/heartbeat.rs`, `heartbeat_names_the_configured_interval`: start the daemon,
  then a busy `dev` session as in `idle_watcher_receives_heartbeat_for_busy_peer`, then through
  `daemon.detach` a session `arch` with `--name arch --harness generic --deliver auto --watch dev
  --heartbeat 2s` and the script `stty -echo; printf '\033[?2004h'; cat` (`detach` adds `sh -c`
  itself). `screen_contains_until(&daemon.home, &["screen", "arch"], "Heartbeat: you have been idle
  for 2s.")` with that whole literal; assert the command succeeded and stdout contains it.

## 3. Claims about existing code

| claim | file:line or test | verified how |
| --- | --- | --- |
| seconds longer than 11 digits are rejected; micros are exactly 6 digits | `src/slack/envelope.rs:96-108` | read |
| no accepted test value has 11 digits; 12 digits are in the rejected list | `tests/slack/watch/events.rs:41-71` | read |
| a path that exists and is not a directory fails with that text | `src/layout.rs:158-168` | read |
| `ensure` checks the root first | `src/layout.rs:138-152` | read |
| the body starts `Heartbeat: you have been idle for {interval}.` with `2s` for two seconds | `src/daemon/notices.rs:81-85`, `src/messaging.rs:98-107` | read |
| an auto-delivery `cat` watcher shows the heartbeat on its screen | `tests/daemon_cli/notice_pins.rs:310-355` | read (passing test) |

## 4. Out of scope

Production code; other ledger rows; changing existing tests or helpers.

## 5. Acceptance

1. The three tests pass on the current code (contract tests).
2. `cargo test --test slack`, `--test layout`, `--test daemon_cli` (or the target that holds each
   file), `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. Scratch snapshot only, bounded as `AGENTS.md` says; no mutant touches a re-exec path. Each fails
   its named test:
   - M1: `secs_str.len() > 11` becomes `>= 11` (Slack test).
   - M2: the `Ok(_)` arm of `ensure_directory` becomes a no-op (layout test).
   - M3: `heartbeat_body` renders `interval + Duration::from_secs(1)` (heartbeat test).
4. `scripts/codescene-count.sh compare` of `origin/develop` against the staged tree shows no added
   finding.

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium).
Tester: OMP, opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0. All changes are
`engineering` (tests only).

| stage | found by | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | "compare through `squash`" would send the developer to a private helper in a sibling module, or weaken the literal; the wait helper asserts the raw substring anyway | clause removed before lock |

The tester found nothing: its cap and message-path mutants are killed. A heartbeat body that always
says `2s` passes `daemon_cli` and is killed by the existing `heartbeat_body_matches_digest_example`.
