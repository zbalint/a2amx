# Spec 3j46: `kill --now` without `--yes` still asks for confirmation

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j46-2026-12-10`. Location: main checkout, branch `develop`, from the commit
that holds this spec (22c4fa1 or later). Test-only.

Scope (edit): `tests/daemon_cli/kill_and_down.rs` (one new test), `docs/verification-debt.md` (delete the 3j45 row
"confirmation guard in `kill_one`"), the spec's own review record. Does not touch: any file under `src/`, `AGENTS.md`, other tests.
Public seam: the real `a2amx kill` command against a real daemon (`run`, the helpers of `tests/daemon_cli`).

## 1. Why

The ledger row from spec 3j45 records that no test runs `kill <running> --now` without `--yes`, so a mutant of the
confirmation guard in `kill_one` (`src/commands/sessions.rs`: `if running && !options.yes`) that also skips the prompt
when `--now` is set would pass the suite. `--now` skips the graceful exit; it is not consent to end a running session.
The sibling test `kill_running_session_requires_confirmation_without_a_terminal` pins the refusal for a plain `kill`;
this spec pins it for `kill --now`. The owner's delegate asked for the regression test (m_12389, advisory).

## 2. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| Without a terminal and without `--yes`, `kill <running>` exits non-zero with `a2amx: refusing to kill: session {id} is running; pass --yes to end it\n` and leaves the session running | `tests/daemon_cli/kill_and_down.rs:4-26` (existing test) | read |
| `kill <running> --now` without `--yes` behaves the same (the guard reads only `yes`) | `src/commands/sessions.rs:175` (`if running && !options.yes`); tester probe of 3j45: exit 1, same message, session still running | read; probed by the tester |
| No existing test runs `kill <session> --now` without `--yes` | `rg -n '"kill"' tests \| rg -- --now \| rg -v -- --yes` matches only `tests/refs_and_list.rs:248` (`kill --exited --now`, which the CLI rejects: `--exited` conflicts with `--now`, `src/cli.rs:151`); the other `kill` calls with `--now` (`kill_and_down.rs:228`, `confine_show.rs:97,555`, `peer_exit_watch.rs:164`) all pass `--yes` | probed (grep at lock) |
| The helpers `run`, `stdout`, `stderr` and `Cleanup` are defined in `tests/daemon_cli/main.rs:18,33,37,79` and reach the file through `use super::*` | `tests/daemon_cli/kill_and_down.rs:1` | read |
| Without a terminal `confirm` returns the refusal before `client.kill`; `run` gives the child a null stdin, so the test cannot wait on a prompt | `src/terminal.rs:298-301`, `src/commands/sessions.rs:175-187`, `tests/daemon_cli/main.rs:18-22` | read |

## 3. Change

Add after `kill_running_session_requires_confirmation_without_a_terminal` in `tests/daemon_cli/kill_and_down.rs` a test
`kill_now_without_yes_still_refuses_without_a_terminal` that: starts a daemon in a temp home, creates a detached
`sh -c "sleep 30"` session, runs `kill <id> --now`, asserts the status is not success, asserts stdout is empty, asserts stderr equals
`a2amx: refusing to kill: session {id} is running; pass --yes to end it\n`, and asserts `list` still shows the id as
`running`. It does not kill the session itself and relies on `Cleanup`, like `kill_declined_at_the_prompt_leaves_the_session_running` (`:29-62`), not the sibling at `:4`, which ends with `kill --yes`. No production change.
No new helper. The test is a near-copy of its sibling and may raise a CodeScene duplication finding on this file; that is accepted and recorded in the review record, since a single-purpose fixture would be a change made for the finding, not for the reader (edit of the sibling tests is out of scope).

Delete the `confirmation guard in kill_one` row from `docs/verification-debt.md`.

## 4. Out of scope

The tty half (`kill --now` on a terminal prompts, then skips Ctrl-D only after `y`); `daemon stop`; `team down`; any
`src/` change.

## 5. Acceptance

1. `cargo test --test daemon_cli kill_now_without_yes` passes (one test, a contract test: it passes on the old code,
   so there is no red phase; the mutant is the proof); `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`
   pass; the architect runs the full suite fresh under the memory guard.
2. Mutation (tester, scratch snapshot, bounded as in AGENTS.md): in `src/commands/sessions.rs` change
   `running && !options.yes` to `running && !(options.yes || options.now)`; the new test must fail and no other
   test is required to. Also `running && !options.yes` to `false` must fail the new test (the sibling tests at `:4` and `:29` fail too, the latter after its 10 s wait; rustc warns dead_code for the unread `options.yes`, which is not a build error).
3. `git diff --stat` lists only the test file, the ledger and the spec; `rg -n 'confirmation guard' docs/verification-debt.md`
   matches nothing.
