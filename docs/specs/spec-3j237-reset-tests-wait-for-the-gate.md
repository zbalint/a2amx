# Spec 3j237: the reset tests wait for the reset gate

## 0. Status

LOCKED. Scope: `tests/daemon_cli/reset.rs` and `tests/daemon_cli/team_reset.rs`. No product code. Main checkout, branch `develop`, context
`a2amx-flake-repro-2026-12-29`.

## 1. Why

The fake composers (`fake_reset_composer`, `fake_timeout_composer`) tell the daemon they are ready
by writing `ESC[?2004h`. A test that runs `reset` right after `new` can be rejected with
`not_ready: reset gate rejected step 1 of 2: screen not ready`, which loaded runs have shown. With
a 2 s sleep before the write, `reset_runs_configured_steps_in_order` fails with exactly that. Spec
3j233 fixed the same race in the graceful-exit tests.

## 2. Change

Before the reset command, wait for each named session with
`screen_contains_until(home, &["explain", name], "reset: gate open")`, at exactly these sites:

- `reset.rs`: the default-clear test (`worker`), the step-timeout test (first reset only,
  `worker`), the configured-steps test (`worker`), the busy test (before the first reset only).
- `team_reset.rs`: the file-order test (`config-alpha`, `config-beta`), the missing-and-exited test
  (`config-ready`), the not-ready test (`config-first`, `config-last`), the except test
  (`config-reset`), the explicit-names test (`alpha`, `beta`).

No wait anywhere else. The draft test must not wait: before typing it would stop covering a draft
on an unready session, and after typing the gate never opens. No wait between the two concurrent
requests or before the retry that follows the step timeout (the gate is closed by then, on
purpose). Preview, exclusion and skip tests do not wait, and `not-ready` never does.

## 3. Out of scope

Product code, deadlines, assertions, the fixtures' behaviour.

## 4. Acceptance

- Red before, green after: with a temporary `time.sleep(2)` before the first write of **both**
  fake composers, run `cargo test --test daemon_cli reset`. Report which tests fail before the
  change; after it, all pass. Remove the sleeps. The red run cannot show every exposed site, since
  an earlier step of the same command can give a later session the time it needs.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| A delayed ready signal fails the configured-steps test with `not_ready` | temporary edit, restored | probed |
| The composers write `ESC[?2004h` once at start | `tests/daemon_cli/main.rs:118-135`, `tests/daemon_cli/reset.rs:15-34` | read |
| A ready generic session's `explain` contains `reset: gate open` | `tests/daemon_cli` `ready_generic_explain_reports_state_and_open_reset_gate` | read (test name) |
| `team up --detach` does not wait for the gate, and `team reset` runs its sessions one after another | `src/commands/team.rs:685-739,805-810,883-902` | read by the consultant |
| `explain` and the reset submission use the same gate decision; nothing is reserved by the preview | `src/daemon/views.rs:192-204`, `src/session/reset.rs:123-178` | read by the consultant |
