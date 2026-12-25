# Spec 3j197: the daemon CLI wait helper fails when its text never appears

## 0. Status

LOCKED.

Scope: `tests/daemon_cli/main.rs`, `tests/daemon_cli/peer_exit_watch.rs`. Tests only; no `src/`
change. Location: main checkout, branch `develop`. Context:
`a2amx-codescene-triage-2026-12-22`.

## 1. Why

`screen_contains_until` returns the command output when the expected text appears, when the command
fails, or when 10 s pass, and does not say which. A caller that asserts only success therefore
passes without its text. `team_up_forwards_watch_entries` does: `team up` names the sessions
`config-watcher` and `config-peer`, the test lists messages for `watcher`, gets an empty table with
exit status 0, waits 10 s and passes. So forwarding `watch` through `team up` is not pinned.

Rejected: fixing only that test (the next caller can fall into the same trap, as earlier ones did).

## 2. `tests/daemon_cli/main.rs`

`screen_contains_until` keeps its name, signature, predicate and return value, gains
`#[track_caller]`, and before returning asserts that the command succeeded (message: its stderr)
and that stdout contains `expected` (message: the command arguments, the expected text and the stdout;
some callers loop over several session names). Callers' own assertions stay as they are.

Accepted cost: at two callers in `reset.rs` the helper now fails before the caller's own
`session_diagnostics` message.

## 3. `tests/daemon_cli/peer_exit_watch.rs`

In `team_up_forwards_watch_entries`, list messages for `config-watcher` and wait for
`peer exited: config-peer (code 5)`. The call becomes a statement: the `let messages` binding and the
repeated success assertion after it go. The assertion on `up` stays.

## 4. Out of scope

Other wait helpers, other callers' assertions, `src/` (including whether `messages --session` with
an unknown name should fail; the owner may want that as its own change).

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- Red first: with §2 alone, `cargo test --test daemon_cli
  peer_exit_watch::team_up_forwards_watch_entries -- --exact` fails on the new contains assertion.
  With §3 it passes.
- Mutants, each alone, in a scratch copy, bounded as `AGENTS.md` says, isolated:
  - `src/daemon/notices.rs`, the subject `peer exited: {name} (code {code})` changed: that test
    fails.
  - `team up` not passing a member's `watch` entries to the new session (`watch: vec![]` at
    `src/commands/team.rs:410`): that test fails. For both mutants it fails on the missing text, after
    a successful listing.
- CodeScene compare as in spec 3j196 adds no row.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| the listing for `watcher` is empty with status 0; `list` shows `config-watcher` with 1 pending message and `config-peer` exited 5 | probe of the test with prints | probed |
| with a print on the missing case, only that test of 98 reaches it | full `daemon_cli` run | probed |
| the subject is built from the session name | `src/daemon/notices.rs:282` | read; the exact listed line is not yet probed |
| no caller expects the command to fail | the same run and `rg` | probed |
