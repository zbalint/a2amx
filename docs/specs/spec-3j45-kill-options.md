# Spec 3j45: `run_kill` and `kill_one` take a `KillOptions`

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j45-2026-12-10`. Location: main checkout, branch `develop`, from the commit
that holds this spec (dce5914 or later).

Scope (edit): `src/commands/sessions.rs`, `src/commands.rs`, `docs/` (review record only). Does not touch: `src/cli.rs`
(the flags and their help stay), `src/commands/daemon.rs` (`run_stop`), `src/commands/team.rs` (`team down`), any test,
`AGENTS.md`. Behaviour-preserving; the CLI, the wire and every message are unchanged. Public seam: the whole suite;
`tests/daemon_cli/kill_and_down.rs` runs the real `kill` command.

## 1. Why

CodeScene flags `run_kill(home, reference, exited, yes, now)` (`src/commands/sessions.rs:118`) and
`kill_one(client, sessions, reference, yes, now)` (`:161`), each with 5 arguments. `yes` and `now` are the two flags
that say how a kill goes: `yes` skips the confirmation prompt, `now` skips the graceful exit. They travel together from
the CLI through `run_kill` into `kill_one` and nowhere else, so `KillOptions { yes, now }` names them once and each
function reads "kill this, with these options". `exited` stays a separate argument of `run_kill`: it selects a
different operation (remove every exited session) and `kill_exited` does not take the options.

Rejected: one struct shared with `daemon stop` (`run_stop(home, yes, now)`, `src/commands/daemon.rs:217`, is the only
other command that takes both flags; its `yes` guards a different question, how many sessions are running, and `team down`
has only `--now` and no prompt, `src/cli.rs:329-338`; unifying them is a design change for its own spec); a `KillTarget`
for `(reference, exited)` (the pair is a mutually exclusive choice the CLI already enforces with `required_unless_present`
and `conflicts_with_all`; a struct would hide that); an enum `KillRequest::{Exited, One { reference, options }}` (it
would also remove the unreachable "kill requires a session or --exited" error, but it changes the CLI-to-commands
mapping and is a larger design change for its own spec).

## 2. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `run_kill` has 5 arguments and `kill_one` 5; both flagged | `src/commands/sessions.rs:118-124`, `161-167`; `cs check` at lock | read, probed |
| `run_kill` has one caller, `commands.rs` (`Command::Kill { session, exited, yes, now }`) | `src/commands.rs:80-85` | read; `rg run_kill src tests` |
| `kill_one` has one caller, `run_kill`; `kill_exited` takes neither flag | `src/commands/sessions.rs:127-133`, `135-158` | read |
| `yes` is read only in `kill_one` (confirmation skip) and `now` only passed to `client.kill(id, now)` | `src/commands/sessions.rs:170-186` | read |
| The CLI declares `yes` and `now` as separate flags; `--exited` conflicts with both | `src/cli.rs:147-159` | read |
| The real command is run by the daemon_cli tests: refusal without `--yes`, decline at the prompt, `--now` | `tests/daemon_cli/kill_and_down.rs` tests 4, 29, 65, 226; `tests/confine_show.rs:97`, `tests/daemon_cli/peer_exit_watch.rs:164` | read |

## 3. Change

In `src/commands/sessions.rs`, above `run_kill`:

```rust
/// How a kill goes: whether to skip the confirmation prompt and whether to skip the graceful exit.
pub(super) struct KillOptions {
    pub(super) yes: bool,
    pub(super) now: bool,
}
```

`run_kill(home: PathBuf, reference: Option<String>, exited: bool, options: KillOptions)` and
`kill_one(client, sessions, reference, options: KillOptions)`. The struct derives nothing and is passed by value:
`run_kill` moves it into `kill_one`, like the sibling option structs `UpOptions` and `ResetArgs` in `team.rs`. `kill_one` reads `options.yes` and `options.now`
where it read `yes` and `now`. `commands.rs` imports `KillOptions` with the other `sessions` items and calls
`run_kill(home, session, exited, KillOptions { yes, now })`. Behaviour unchanged: the same booleans reach the same
statements in the same order.

## 4. Out of scope

`run_stop` and `team down` (the same two flags, a separate decision, see section 1); `kill_exited`; the other
`sessions.rs` finding (none left after this spec); `Command::Kill` in `cli.rs`.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass, under the memory guard; the
   architect runs the full suite fresh.
2. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands/sessions.rs src/commands.rs`: the two argument findings are gone
   and no new finding appears; the architect reads the output.
3. `rg -n 'run_kill\(' src` shows the definition and one call; `rg -n 'kill_one\(' src` the definition and one call.
4. Mutation (tester, scratch snapshot, bounded): `yes` and `now` swapped when `commands.rs` builds `KillOptions`;
   `options.yes` read as `!options.yes`; `options.now` forced to `false` and to `true` in `kill_one`; `exited` and
   `reference` handling untouched. The tester names the test that fails on each (expected: the kill refusal, decline
   and `--now` tests) or classifies the survivor.
5. `git diff --stat` lists only the two source files and the spec.

## 6. Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | False claim: `team down` takes the same two flags as `kill`; it has only `--now` and no prompt, only `daemon stop` shares the pair | rejected-alternative text rewritten on the true fact | engineering |
| Draft review | consultant | The draft left `&KillOptions` or by value open | one form fixed: plain struct, by value, like `UpOptions` and `ResetArgs` | engineering |
| Draft review | consultant | Claims row 3 anchor `139-158` for `kill_exited` was `135-158` | corrected | engineering |
| Draft review | consultant | Enum `KillRequest` alternative not recorded | added to the rejected alternatives | engineering |
| Tester pass | tester | First M1 run built the unmutated checkout (a missing `cd`), a false 14/14 pass | fixed and rerun with a cargo-metadata target check; the invalid run discarded | process |
| Tester pass | tester | No test runs `kill --now` without `--yes` on a running session, so `running && !(yes \|\| now)` would survive | ledger row in `docs/verification-debt.md` (gap, confirmation path, not delivery) | gap |

Mutants: M1 to M6 all killed (M1 by 7 tests, M2 by 9, M3 only by `kill_now_skips_ctrl_d`, M4 by 5, M5 by the refusal and decline tests, M6 by 8). No survivors among the listed mutants; the unlisted `yes || now` mutant is the ledger row. cs: `commands/sessions.rs` 9.68 to 10.00 (both argument findings gone), `commands.rs` 10.00. The change is `engineering-marginal` per the consultant (a senior would not have bothered at 5 arguments, and the result reads no worse: `KillOptions` names the consent and the method of one kill). Architect fresh checks under the memory guard: `cargo test` 2012 passed, 0 failed, 74 suites; clippy and `cargo fmt --check` clean; `cs check` 10.00 on both files.
