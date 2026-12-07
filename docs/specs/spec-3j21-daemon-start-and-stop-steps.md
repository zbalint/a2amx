# Spec 3j21: `daemon start` (background) and `daemon stop` run in named steps

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j21-2026-12-07`. Developer plan file: `target/scratch/3j21/plan.md`.
Developer: junior (moves and splits of two functions in one file; no behaviour change; no new type).

**Scope (may be edited):** `src/commands/daemon.rs` only.
**Does not touch:** `src/commands.rs` (the three entry signatures `run_daemon`, `run_daemon_background`, `run_stop` stay as they are), `src/config*`, any test, `docs/` (except the review record and ledger rows the architect adds), `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seam: the `a2amx` binary through `tests/daemon_cli/` (`daemon_lifecycle.rs`, `state_layout.rs`, `reset.rs`, `kill_and_down.rs`) and `tests/common`'s daemon launcher.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/commands/daemon.rs` scores 9.23 with three findings: `run_daemon_background` (Bumpy Road, Complex Method cc = 10, Large Method 85 lines) and `run_stop` (Bumpy Road). `run_daemon_background` does five unrelated things in sequence: refuse when a daemon already answers, validate the settings and open the log (blocking), build the detached `daemon start --foreground` command, spawn it, and poll until it answers. A senior developer would name those steps. `run_stop` mixes the confirmation policy with the stop wait. The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `run_daemon_background` and `run_stop` are called only from `commands.rs` (`run_daemon_action`, the stop arm). | `src/commands.rs` | read (the architect re-greps at lock) |
| `config::Overrides` derives `Debug, Clone, Default` and has exactly the three fields `listen`, `host_name`, `owner_away_secs`, the same three the background function receives. | `src/config/daemon_file.rs:15` | read |
| Side-effect order today: (1) the already-running check; (2) on a blocking thread `layout.ensure()` (creates directories), `load_daemon` (validates `daemon.toml` and the overrides, creates nothing), then opens `daemon.log` (0600, append), then resolves `current_exe`; (3) builds and spawns the child with `setsid`; (4) polls every 100 ms: child exited, else daemon answers (prints the `listening on` lines and returns), else a 10 s deadline. A rejected request (running daemon, bad settings) leaves the directories `ensure` made and, for bad settings, no `daemon.log` (pinned at `tests/daemon_cli/daemon_lifecycle.rs:307`). | `daemon.rs:57-143` | read |
| Test coverage of the texts (architect's and consultant's grep): asserted: `no daemon running`, `not stopped`, `stopped`, `refusing to stop: ...`, the substring `already running` (not the `(listening on ...)` tail), the `listening on` lines, the 0600 mode of `daemon.log`, no `daemon.log` after a rejected config (`daemon_lifecycle.rs:307`). NOT asserted: `daemon exited during startup` (only one alternative of an OR at `daemon_lifecycle.rs:168-172`, whose home is a file, so `layout.ensure()` fails before any spawn: no test makes the spawned child exit), `daemon did not become ready within 10s` for `daemon start`, `daemon did not stop within 30s`, `cannot open daemon.log`, `cannot start the daemon`, the `unknown address` fallback, and the outcomes of `stop_confirmed` without `--yes` on a terminal (every stop of a live daemon passes `--yes`; the bare stops are with no daemon or with the refusal error). | `tests/` | probed (architect, consultant) |
| The architect's probe of the target shape (scratchpad, nothing in the tree) scores 10.00 over `cs check --file-name daemon.rs`. | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

`run_daemon_background` keeps its signature and becomes the sequence:

1. `refuse_when_running(&home).await?` (the check and its error, unchanged);
2. build one `crate::config::Overrides { listen, host_name, owner_away_secs }`;
3. `check_config_and_open_log(&home, &log_path, &overrides).await?` returning `anyhow::Result<(std::fs::File, PathBuf)>` (the log and `daemon::current_exe()`): the blocking body that is inline today, unchanged, with the order `ensure`, `load_daemon`, open log, `current_exe` (the name lists the steps in that order); it clones the three borrowed arguments into the `'static` blocking closure;
4. `spawn_background_daemon(&home, &overrides, exe, log) -> anyhow::Result<std::process::Child>`: the command construction (`--home`, `daemon start --foreground`, then `--owner-away-secs`, each `--listen`, `--host-name`, in that order), the stdio redirection, the `setsid` `pre_exec` with its `SAFETY:` comment, and `.spawn().context("cannot start the daemon")`; `log.try_clone()?` keeps no `.context`;
5. `async fn wait_until_ready(mut child: std::process::Child, home: &Path, log_path: &Path) -> anyhow::Result<()>`: the poll loop with its three outcomes unchanged, returning `Ok(())` as soon as the daemon answers; it prints nothing. `run_daemon_background` then prints, after `wait_until_ready(...).await?`, the `listening on` lines with its own `for addr in read_addrs(&home).await?.lines()` (the same read after the same successful connect, so no behaviour change). No helper exists for the printing.

`run_stop` keeps its signature: connect, sessions, `stop_confirmed(running, yes)` (new private `async fn stop_confirmed(running: usize, yes: bool) -> anyhow::Result<bool>`: `Ok(true)` without a prompt when `running == 0 || yes`, else the `confirm` call with its two texts, whose refusal error still comes out), shutdown, `wait_until_stopped(&home)` (new private: the 30 s poll and its error), the `stopped` line. The `no daemon running` and `not stopped` lines stay where they are.

All new functions are private to the file, not `pub`. No other type, parameter object or trait. No error text, order, timeout or argument vector changes.

## 4. Pins

None is required before the edit: the moved behaviours are pinned by the existing suites for the texts the claims table lists. The developer lists the suite that reaches each of the five steps and each of `stop_confirmed`'s three outcomes before editing and reports a step no test reaches. The untested texts and outcomes of the claims table are recorded by the architect in `docs/verification-debt.md`: the 10 s and 30 s deadlines (no seam), `cannot open daemon.log` and `cannot start the daemon` (no seam), and two gaps a test could close: the spawned child exiting during startup (for example a `--listen` address `load_daemon` accepts and the child cannot bind) and `stop_confirmed` answering without `--yes` on a terminal.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j21-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded" (process limit, `timeout`, `pgrep -c -x a2amx` against its starting count plus 40).

**Isolation (the plan marks each mutant):** forbidden, because the background start re-executes the binary: `--home`, the `daemon start --foreground` arguments, `current_exe`, `setsid` and the spawn itself (a mutant that makes the child take the background path again recurses, spec 3j19). Forbidden, because `tests/daemon_cli/main.rs` `Cleanup` stops each test's daemon with the mutated binary's `daemon stop --yes` (a mutant that breaks that stop leaks one detached daemon per test): skipping `client.shutdown`, and a `stop_confirmed` that always prompts. Reordering the three override pairs by name (`--owner-away-secs`, `--listen`, `--host-name`) is allowed (isolated: `--foreground` stays).

Allowed, each isolated, each to be killed by a named test or classified: (1) `refuse_when_running` skipped (killed by `background_refuses_when_already_running`; the second child loses the lock and exits); (2) `check_config_and_open_log` opens the log before `load_daemon` (killed by `daemon_lifecycle.rs:298-309`); (3) the log opened without `append` (observable only if a test reads two starts; classify); (4) `wait_until_ready` ignores the child exit (expected to survive: gap, see section 4); (5) `run_daemon_background` prints no `listening on` line; (6) `stop_confirmed` returns `true` when `running > 0 && !yes` (killed by `stop_refuses_to_end_sessions_without_a_terminal`); (7) `stop_confirmed` drops `running == 0 ||` (expected to survive: gap); (8) `wait_until_stopped` returns at once (a stop that does not wait; classify); (9) the override pairs reordered. What the spec does not say: classify any survivor there.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test daemon_cli` and the suites the developer lists. The suite starts and stops detached daemons: after each run `pgrep -c -x a2amx` is back to its starting count. Then the edit.
2. Same suites, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands/daemon.rs`: 10.00, no warn.
4. `git status --short` shows only `src/commands/daemon.rs`; scratch deleted.

## 7. Out of scope

`run_daemon` (the foreground path; one function, no finding), `run_daemon_status`, the foreground/background gap already in the ledger, giving `run_daemon_background` a `config::Overrides` parameter instead of three (a signature change that touches `commands.rs` and `run_daemon`; a later cleanup if the owner wants it), any rename.

## 8. Review record (pre-lock)

Consultant findings: F1 (high) mutants 7 and 9 leak daemons because the test `Cleanup` stops with the mutated binary (accepted: forbidden, plan marks isolation); F2 the plan contradicted itself on the argument vector (accepted: forbid only the re-exec arguments); F3 coverage overstated: the child-exit branch, the `running == 0 && !yes` outcome and the `cannot start`/`unknown address` texts are unreached (accepted: row corrected, ledger rows, mutants 4 and 7 expected survivors); F4 clone, return types, no `.context` on `try_clone` (accepted); F5 rename to `check_config_and_open_log` (accepted); F6 `print_listening` is a single-caller helper added for cs (accepted: dropped; probe still 10.00); the rest confirmed.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash (its advisor model is not exposed). BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | F1 (high): mutants 7 and 9 leak detached daemons because the test `Cleanup` stops with the mutated binary | forbidden, plan marks isolation per mutant | engineering |
| Draft review | consultant | F2: the plan forbade the argument vector and asked to classify its reorder | only the re-exec arguments forbidden | engineering |
| Draft review | consultant | F3: coverage claims overstated (child exit, `running == 0 && !yes`, `cannot start`, `unknown address` unreached; `already running` tail not asserted) | claims row corrected, ledger rows | engineering |
| Draft review | consultant | F4, F5: clone into the closure, return types, no `.context` on `try_clone`; name listed the steps in reverse | spec text, rename to `check_config_and_open_log` | engineering |
| Draft review | consultant | F6: `print_listening` was a single-caller helper added for cs | dropped; the caller prints; probe still 10.00 | engineering |
| Tester pass | tester | The spec predicted mutant 8 (stop does not wait) would survive; it is killed by `kill_and_down::daemon_stop_gracefully_exits_idle_session` | claim corrected here, no ledger row | engineering |
| Tester pass | tester | Mutants 7 (drop `running == 0 \|\|`) and 10 (print the last address in the refusal) survived | two pins added by the architect, each shown failing under its mutant | engineering |
| Tester pass | tester | Mutants 3 and 4 survive | ledger rows (gap) | engineering |
| Architect review | architect | Running my two pin-checks in the checkout (not a scratch snapshot) leaked three test daemons, found by `pgrep` and stopped with their own `daemon stop --yes`; the checkout file was restored by checksum | recorded as the architect's own deviation from "mutants run only in a scratch snapshot" | process |

Result: 10 mutants: 5 killed by the existing suite (1, 2, 5, 6, 8), mutant 9 equivalent, 7 and 10 closed by new pins, 3 and 4 gaps in the ledger. cs: `daemon.rs` 9.23 to 10.00.
