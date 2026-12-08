# Spec 3j25: `gateway_proc::stop` runs in three named steps

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j25-2026-12-08`. Developer plan file: `target/scratch/3j25/plan.md`.
Developer: junior (a move of existing statements into three private functions, no new behaviour; the stop paths are pinned by `tests/gateway_background.rs`).

**Scope (may be edited):** `src/gateway_proc.rs` only: the body of `stop` and three private functions placed right after it.
**Does not touch:** any other source file, public signatures, `docs/` (except the review record the architect adds), `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seams: `gateway_proc::stop` through `tests/gateway_stop.rs` (new, the lock commit) and `tests/gateway_background.rs` (`stop_without_gateway_reports_no_gateway_running`, `stop_rejects_unrelated_pid_and_missing_or_dead_process`, `stop_signals_verified_nonleader_only_without_killing_runner_group`, and the daemon-level `background_gateway_lifecycle_survives_launcher_and_stops_by_group`, `foreground_gateway_is_stoppable`; these two skip silently without bubblewrap unless `A2AMX_REQUIRE_BWRAP=1`, so every run of them sets it).

## 1. Why

Owner goal (standing): zero CodeScene findings, reached by a better design and never by satisfying the number. `gateway_proc::stop` (74 lines) has three findings: Complex Method (cc 12), Bumpy Road (2 bumps) and Large Method. It does three jobs in one body: prove that the pid in `gateway.pid` is this directory's `gateway run` process, signal it, and wait for the lock to free. Each job is a step a reader can name, and the first one is the security check ("is it safe to signal this pid"), which deserves a name and a doc comment. This is a move of statements, not a behaviour change.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `stop` has one caller in `src`, `commands/gateway.rs:108` (through `spawn_blocking`), plus the tests; it is public and its signature does not change. | grep | read |
| The order of effects today: read lock state, require a pid, read `/proc/<pid>/cmdline` (at most 64 KiB, larger is refused), match `--home <canonical home> gateway run` as a consecutive window of arguments, only then compute process groups and send `TERM` (group when the target leads a group that is not ours, else the process; `ESRCH` from the signal call is tolerated, but `getpgid` before it uses `?`), then poll `state` every 100 ms up to `STOP_WAIT`, and on `NotRunning` remove `gateway.pid`. A refused request sends no signal and leaves `gateway.pid` in place. | `src/gateway_proc.rs:198-272` | read |
| The error texts "missing or unreadable" (stays in `stop`), the three "refusing to signal pid {pid}: it is not the gateway for this a2amx directory" (three places), "the gateway holds the lock but its process {pid} is gone (killed by hand?); end it with: kill -TERM -- -{pid}" and "the gateway (pid {pid}) did not stop within 5s" are asserted by substring in `tests/gateway_background.rs:77,84,85,89,138`. | grep | read |
| The architect's probe of the target shape (scratchpad, nothing in the tree) takes `gateway_proc.rs` from 9.43 to 10.00: no finding left. | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

`stop` keeps its signature and becomes the sequence `state` (not running gives `NotRunning`), `pid` required (same error), `verify_gateway_process(home, pid)?`, `signal_gateway(pid)?`, `wait_for_exit(home, pid)?`, `Ok(StopOutcome::Stopped { pid })`. The three private functions, placed in this order right after `stop`:

1. `fn verify_gateway_process(home: &Path, pid: u32) -> Result<()>`: everything from opening `/proc/<pid>/cmdline` to the command-line match, unchanged, including the three refusal texts, the 64 KiB bound, the `shortcut:` comment (kept on the match) and the `is gone` error. It sends nothing and writes nothing.
2. `fn signal_gateway(pid: u32) -> Result<()>`: `Pid` conversion, both process groups, the group-or-process choice, and the existing `ESRCH`-tolerant `if let Err(error) = signal_result && error != rustix::io::Errno::SRCH { return Err(error.into()); }` followed by `Ok(())`, unchanged.
3. `fn wait_for_exit(home: &Path, pid: u32) -> Result<()>`: the deadline loop written as `while !matches!(state(home)?, State::NotRunning)` with the deadline check and the 100 ms sleep inside, then the `gateway.pid` removal (`let _ =` as today) after the loop.

One-line doc comments. No parameter object, trait or new type. Behaviour is identical, including the order: nothing is signalled before the command line is verified, and `gateway.pid` is removed only after the lock is seen free.

## 4. Pins

The existing stop tests pass on the old code. Before the lock the architect found four behaviours no test pinned and added `tests/gateway_stop.rs` (four named tests, one helper `stop_fake_gateway`, `cs check` 10.00), each shown failing under its mutant on the old code with `src/gateway_proc.rs` restored by checksum: `stop_refuses_a_gateway_of_another_home` (a command line naming another home; drop `--home <home>` from the match), `stop_refuses_a_command_line_over_the_bound` (65537 bytes; bound removed) and `stop_accepts_a_command_line_of_exactly_the_bound` (65536 bytes; `>` to `>=`), `a_gateway_that_does_not_stop_keeps_its_pid_file` (the pid file removed on timeout, or before the wait). The developer does not edit tests.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j25-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded". The gateway tests spawn real `sh` and `sleep` processes and some start a daemon: mark each mutant isolated or not, and do not run a mutant on a path that re-executes the binary. Mutants, each to be killed by a named test or classified: (1) signal before verify (swap steps 1 and 2); (2) verify matches `gateway run` without `--home <home>`; (3) the 64 KiB bound removed or off by one; (4) `ESRCH` treated as an error; (5) always the process, never the group; (6) always the group; (7) `gateway.pid` not removed after a stop; (8) `gateway.pid` removed on timeout; (9) the deadline never checked; (10) the pid file removed before the lock is seen free; (11) the match drops `--home <home>`; (12) the 64 KiB bound removed or `>` changed to `>=`.

Classified, not killed: `ESRCH` from the signal call treated as an error is a race with the process exiting between `getpgid` and `kill` (no seam); dropping `&& target_group != own_group` differs only when the target leads the caller's own group (no seam); a `File::open` error other than `NotFound` and an empty command line both give the refusal text and cannot be made deterministically through `stop` (no seam). Mutant 9 (deadline never checked) is killed only by a hang, so run it under `timeout`. Mutants 5 and 7 are killed only by the bubblewrap tests: run the suite with `A2AMX_REQUIRE_BWRAP=1` and treat any `skipping real-bubblewrap test` line as a not-run result. The plan also asks what the spec does not say: the error of a non-NotFound `File::open`, an empty command line.

## 6. Order of work and acceptance

1. Baseline: `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast --test gateway_background --test gateway_stop`. Then the edit.
2. Same binary, then `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/gateway_proc.rs`: no finding.
4. `git status --short` shows only `src/gateway_proc.rs`; scratch deleted.

## 7. Out of scope

`acquire`, `open_log`, `log_progress`, `sanitize_tail`, `state` (no finding), editing `tests/gateway_background.rs` (cs 6.91, its own spec later), any change of an error text, moving the process helpers into a module.

## 8. Review record (pre-lock)

Consultant (Claude, model not confirmed) findings, all absorbed: F1 the two bubblewrap tests skip silently without `A2AMX_REQUIRE_BWRAP=1` (the architect probed: bubblewrap works in this session and `gateway_background` ran with no skip line; the variable is now required in the acceptance commands); F2 a mutant dropping `--home <home>` survived (a gap on a security path); F3 mutants 8 and 10 survived; F4 the 64 KiB bound survived; F2 to F4 are the pins of section 4, in a new file because `tests/gateway_background.rs` is 873 lines at cs 6.91; F5 section 4 and section 7 contradicted each other and section 0 (fixed); F6 the `ESRCH` claim covered only the signal call; F7 the `target_group != own_group` mutant was unlisted; F8 (nit) the claims row said two callers in `src`. The consultant confirmed the effect order, the error texts and the equivalence of the loop-to-`while` rewrite, and tagged the split `engineering`. F8's smaller-diff form (keep the existing let-chain, then `Ok(())`) is adopted in section 3.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed this session; pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna (advisor model not exposed); tester (omp) opencode-go/deepseek-v4.1-flash (advisor model not exposed). BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | F1: the two bubblewrap tests skip silently without `A2AMX_REQUIRE_BWRAP=1` | variable required in every acceptance command; architect probe: bubblewrap works here | engineering |
| Draft review | consultant | F2: nothing pinned a gateway of another home (a security-path gap); F3, F4: pid file on timeout and the 64 KiB bound unpinned | four pins in new `tests/gateway_stop.rs`, each shown failing under its mutant | engineering |
| Draft review | consultant | F5 section 4 versus section 7 contradiction; F6 ESRCH claim imprecise; F7 unlisted mutant; F8 nit | spec text; the smaller-diff let-chain adopted | engineering |
| Tester pass | tester | F1: the spec called an empty command line "no seam"; an unreaped zombie reaches it deterministically and a mutant accepting it survived (a security-path gap) | pin `stop_refuses_a_zombie_with_an_empty_command_line` added by the architect, shown failing under the mutant; the spec's claim was false | engineering |
| Tester pass | tester | survivors: ESRCH as error, swallowed `getpgid` error (both a process-exit race), `take()` removed with the size check kept (read size unobservable) | `docs/verification-debt.md` rows, class no seam | none |

Tester pass: 17 distinct mutants; 11 killed, 2 killed only by a hang (deadline never checked, deadline recomputed in the loop: no assertion can fail, run under `timeout`), 4 survivors as above (the empty command line closed by the new pin). The architect reran the new pins' mutants in the checkout (file restored by checksum). Result: cs `gateway_proc.rs` 9.43 to 10.00.
