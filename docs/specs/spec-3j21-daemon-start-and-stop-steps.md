# Spec 3j21: `daemon start` (background) and `daemon stop` run in named steps

## 0. Status

DRAFT (pre-lock consultant review pending). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j21-2026-12-07`. Developer plan file: `target/scratch/3j21/plan.md`.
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
| The error texts `a2amx daemon is already running (listening on ...)`, `daemon exited during startup (...)`, `daemon did not become ready within 10s`, `daemon did not stop within 30s`, `refusing to stop: ...`, `not stopped`, `no daemon running`, `stopped` and the 0600 mode of `daemon.log` are asserted by tests except `cannot open daemon.log`, `did not become ready within 10s` for `daemon start` and `daemon did not stop within 30s`. | `tests/` grep | probed (the architect's grep of each text; `tests/daemon_cli/reset.rs` and `tests/gateway_background.rs` hold other `did not become ready`/`did not stop` texts) |
| The architect's probe of the target shape (scratchpad, nothing in the tree) scores 10.00 over `cs check --file-name daemon.rs`. | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

`run_daemon_background` keeps its signature and becomes the sequence:

1. `refuse_when_running(&home).await?` (the check and its error, unchanged);
2. build one `crate::config::Overrides { listen, host_name, owner_away_secs }`;
3. `open_log_and_check_config(&home, &log_path, &overrides).await?` returning `(std::fs::File, PathBuf)` (the log and `daemon::current_exe()`): the blocking body that is inline today, unchanged, with the order `ensure`, `load_daemon`, open log, `current_exe`;
4. `spawn_background_daemon(&home, &overrides, exe, log) -> anyhow::Result<std::process::Child>`: the command construction (`--home`, `daemon start --foreground`, then `--owner-away-secs`, each `--listen`, `--host-name`, in that order), the stdio redirection, the `setsid` `pre_exec` with its `SAFETY:` comment, and `.spawn().context("cannot start the daemon")`;
5. `wait_until_ready(child, &home, &log_path).await`: the poll loop and its three outcomes unchanged, with the `listening on` printing moved to `print_listening(home)` (the loop's `for addr in read_addrs`), also private.

`run_stop` keeps its signature: connect, sessions, `stop_confirmed(running, yes)` (new private: returns true without a prompt when `running == 0 || yes`, else the `confirm` call with its two texts), shutdown, `wait_until_stopped(&home)` (new private: the 30 s poll and its error), the `stopped` line. The `no daemon running` and `not stopped` lines stay where they are.

All new functions are private to the file, not `pub`. No other type, parameter object or trait. No error text, order, timeout or argument vector changes.

## 4. Pins

None is required before the edit: the moved behaviours are pinned by the existing suites for the texts the claims table lists. The developer lists the suite that reaches each of the five steps and each of `stop_confirmed`'s three outcomes before editing and reports a step no test reaches. The three untested texts (claims table) are recorded by the architect in `docs/verification-debt.md`; they are timing paths (a 10 s and a 30 s deadline) a test cannot reach without a seam.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j21-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded" (process limit, `timeout`, `pgrep -c -x a2amx` against its starting count plus 40).

**Forbidden mutants (not isolated: the background start re-executes the binary):** anything on the `"--foreground"` argument or the `daemon start` argument vector, on `current_exe`, on `setsid`, and on the spawn itself. The reason: a mutant that makes the child take the background path again recurses (spec 3j19).

Allowed mutants, each to be killed by a named test or classified: (1) `refuse_when_running` skipped; (2) `open_log_and_check_config` runs `load_daemon` after the log open (observable through `daemon_lifecycle.rs:307`); (3) the log opened without `append` (observable only if a test reads two starts; classify); (4) `wait_until_ready` ignores the child exit; (5) `print_listening` prints nothing; (6) `stop_confirmed` returns `true` when `running > 0 && !yes`; (7) `stop_confirmed` always prompts; (8) `wait_until_stopped` returns at once (a stop that does not wait); (9) `run_stop` skips `client.shutdown`. What the spec does not say: the overrides order of `--owner-away-secs`, `--listen`, `--host-name` is not observable by the daemon; classify any survivor there.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test daemon_cli` and the suites the developer lists. Then the edit.
2. Same suites, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands/daemon.rs`: 10.00, no warn.
4. `git status --short` shows only `src/commands/daemon.rs`; scratch deleted.

## 7. Out of scope

`run_daemon` (the foreground path; one function, no finding), `run_daemon_status`, the foreground/background gap already in the ledger, giving `run_daemon_background` a `config::Overrides` parameter instead of three (a signature change that touches `commands.rs` and `run_daemon`; a later cleanup if the owner wants it), any rename.
