# Spec 3j25: `gateway_proc::stop` runs in three named steps

## 0. Status

DRAFT (awaiting consultant review). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j25-2026-12-08`. Developer plan file: `target/scratch/3j25/plan.md`.
Developer: junior (a move of existing statements into three private functions, no new behaviour; the stop paths are pinned by `tests/gateway_background.rs`).

**Scope (may be edited):** `src/gateway_proc.rs` only: the body of `stop` and three private functions placed right after it.
**Does not touch:** any other source file, public signatures, `docs/` (except the review record the architect adds), `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seams: `gateway_proc::stop` through `tests/gateway_background.rs` (`stop_without_gateway_reports_no_gateway_running`, `stop_rejects_unrelated_pid_and_missing_or_dead_process`, `stop_signals_verified_nonleader_only_without_killing_runner_group`, and the daemon-level `background_gateway_lifecycle_survives_launcher_and_stops_by_group`, `foreground_gateway_is_stoppable`).

## 1. Why

Owner goal (standing): zero CodeScene findings, reached by a better design and never by satisfying the number. `gateway_proc::stop` (74 lines) has three findings: Complex Method (cc 12), Bumpy Road (2 bumps) and Large Method. It does three jobs in one body: prove that the pid in `gateway.pid` is this directory's `gateway run` process, signal it, and wait for the lock to free. Each job is a step a reader can name, and the first one is the security check ("is it safe to signal this pid"), which deserves a name and a doc comment. This is a move of statements, not a behaviour change.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `stop` has two callers in `src`: `commands/gateway.rs:108` (through `spawn_blocking`) and the tests; it is public and its signature does not change. | grep | read |
| The order of effects today: read lock state, require a pid, read `/proc/<pid>/cmdline` (at most 64 KiB, larger is refused), match `--home <canonical home> gateway run` as a consecutive window of arguments, only then compute process groups and send `TERM` (group when the target leads a group that is not ours, else the process; `ESRCH` is not an error), then poll `state` every 100 ms up to `STOP_WAIT`, and on `NotRunning` remove `gateway.pid`. A refused request sends no signal and leaves `gateway.pid` in place. | `src/gateway_proc.rs:198-272` | read |
| The three error texts "refusing to signal pid {pid}: it is not the gateway for this a2amx directory" (three places), "the gateway holds the lock but its process {pid} is gone (killed by hand?); end it with: kill -TERM -- -{pid}" and "the gateway (pid {pid}) did not stop within 5s" are asserted by substring in `tests/gateway_background.rs:77,84,85,138`. | grep | read |
| The architect's probe of the target shape (scratchpad, nothing in the tree) takes `gateway_proc.rs` from 9.43 to 10.00: no finding left. | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

`stop` keeps its signature and becomes the sequence `state` (not running gives `NotRunning`), `pid` required (same error), `verify_gateway_process(home, pid)?`, `signal_gateway(pid)?`, `wait_for_exit(home, pid)?`, `Ok(StopOutcome::Stopped { pid })`. The three private functions, placed in this order right after `stop`:

1. `fn verify_gateway_process(home: &Path, pid: u32) -> Result<()>`: everything from opening `/proc/<pid>/cmdline` to the command-line match, unchanged, including the three refusal texts, the 64 KiB bound, the `shortcut:` comment (kept on the match) and the `is gone` error. It sends nothing and writes nothing.
2. `fn signal_gateway(pid: u32) -> Result<()>`: `Pid` conversion, both process groups, the group-or-process choice, and the `ESRCH`-tolerant result (`match signal_result { Err(error) if error != Errno::SRCH => Err(error.into()), _ => Ok(()) }`).
3. `fn wait_for_exit(home: &Path, pid: u32) -> Result<()>`: the deadline loop written as `while !matches!(state(home)?, State::NotRunning)` with the deadline check and the 100 ms sleep inside, then the `gateway.pid` removal (`let _ =` as today) after the loop.

One-line doc comments. No parameter object, trait or new type. Behaviour is identical, including the order: nothing is signalled before the command line is verified, and `gateway.pid` is removed only after the lock is seen free.

## 4. Pins

Before the lock the architect runs the existing `tests/gateway_background.rs` stop tests unchanged on the old code and shows which stop behaviours no test pins (the mutation plan names them). Candidates the architect checks: `gateway.pid` removed after a successful stop; a command line over 64 KiB refused; `ESRCH` tolerated. A pin that cannot be made through `gateway_proc::stop` and a real process goes to `docs/verification-debt.md`. The developer does not edit tests.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j25-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded". The gateway tests spawn real `sh` and `sleep` processes and some start a daemon: mark each mutant isolated or not, and do not run a mutant on a path that re-executes the binary. Mutants, each to be killed by a named test or classified: (1) signal before verify (swap steps 1 and 2); (2) verify matches `gateway run` without `--home <home>`; (3) the 64 KiB bound removed or off by one; (4) `ESRCH` treated as an error; (5) always the process, never the group; (6) always the group; (7) `gateway.pid` not removed after a stop; (8) `gateway.pid` removed on timeout; (9) the deadline never checked; (10) the pid file removed before the lock is seen free. The plan also asks what the spec does not say: the error of a non-NotFound `File::open`, an empty command line.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test gateway_background`. Then the edit.
2. Same binary, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/gateway_proc.rs`: no finding.
4. `git status --short` shows only `src/gateway_proc.rs`; scratch deleted.

## 7. Out of scope

`acquire`, `open_log`, `log_progress`, `sanitize_tail`, `state` (no finding), any change of an error text, a new test for the Linux-only `/proc` read, moving the process helpers into a module.
