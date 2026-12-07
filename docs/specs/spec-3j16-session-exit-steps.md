# Spec 3j16: the session kill and graceful exit name their steps, and one helper signals a process group

## 0. Status

DRAFT (awaiting consultant pre-lock review). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j16-2026-12-07`. Developer plan file: `target/scratch/3j16/plan.md`.
Developer: senior (the kill path ends a confined child: signal order, the `ESRCH` rule and the graceful key sequence are safety behaviour).

**Scope (may be edited):** `src/session/exit.rs` (`kill`, `log_graceful`, `graceful_exit`); `src/session/spawn.rs` (the `signal_group` helper added in 3j15 changes its signature, section 3 item 1, and its one caller `monitor_loop`); `src/session.rs` (only the `Drop` impl at the end of the file); a new in-crate test module `src/session/exit/tests.rs` declared by `#[cfg(test)] mod tests;` at the end of `exit.rs`.
**Does not touch:** `restore_draft`, `begin_delivery` and every other part of `src/session.rs` (spec 3j17), `src/session/reset.rs`, `src/daemon/*`, every existing test, `docs/` (no responsibility moves; the verification-debt ledger is the architect's), `CHANGELOG.md`, `Cargo.toml`, `.semgrep/`, `scripts/`.
Test seam: `Session::spawn`, `Session::kill`, `Session::exit_code`, the child's own side effects, and, for the log lines, a `tracing` subscriber installed by the test with `tracing::subscriber::with_default` (`tracing-subscriber` is already a dependency) writing into a buffer. The existing daemon-level pins (`tests/daemon_cli/kill_and_down.rs`) stay untouched and must still pass.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/session/exit.rs` has three: `kill` (`:14`, Complex Method cc 11) and two Complex Conditionals (`:19`, `:31`); `src/session.rs:658` (the `Drop` impl) has a fourth of the same kind. The same sequence, "signal the process group, treat `ESRCH` (already gone) as success, handle any other error", is written three times in the crate with three error styles: `kill` returns the error twice, `Session::drop` and the spawn monitor log it. 3j15 gave the monitor a helper `signal_group(pid, signal, failure)` that logs; it was said then that a later `session.rs` spec reuses it. `log_graceful` is a four-way `match` that repeats one `tracing::info!` call with fields present or absent, and `graceful_exit` repeats a six-line `enqueue` match for the second Ctrl-D.

A senior developer would write one `signal_group` that returns the error, let each caller choose to log or to return it, give the key press a name, and write the log call once. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `kill` order: set `daemon_ended`; return at once when `exit_code` is set; a non-`Generic` harness with `graceful` tries `graceful_exit` and returns on success; `SIGHUP` to the group (error other than `ESRCH` is returned); wait up to 3 s for exit; then, only when `child_done` is not set, `SIGKILL` to the group (error other than `ESRCH` is returned) and wait for exit without a limit. | `src/session/exit.rs:13-37` | read |
| `Session::drop`: `drop_requested` set, then `SIGHUP` to the group unless `child_done`; an error other than `ESRCH` is logged at warn with "PTY drop signal failed". | `src/session.rs:658-668` | read |
| The 3j15 helper `signal_group(pid, signal, failure: &str)` in `spawn.rs` sends, ignores `ESRCH`, logs any other error at warn with the text `failure`; it has one caller, `monitor_loop` (`Signal::KILL`, "PTY teardown signal failed"). | `src/session/spawn.rs` (cc196c9) | read |
| `log_graceful(outcome, code, error)` logs at info, message "graceful exit", with fields `session`, `outcome`, and `code` and `error` when present (error printed with `Display`). The daemon tests assert the substrings `outcome="exited"`, `outcome="timeout"`, `outcome="skipped" code="not_ready"`. | `src/session/exit.rs:39-65`, `tests/daemon_cli/kill_and_down.rs` | read |
| `graceful_exit`: `begin_reset` error logs `skipped` with its code; the gate reason logs `skipped`; the first Ctrl-D (`0x04`) `enqueue` result `Ok(true)` continues, `Ok(false)` logs `exited` and returns `true`, `Err` logs `skipped` code `input_closed` with the error and returns `false`; for Claude and Agy a 300 ms gap and the same match for the second key; then waits up to 10 s. | `src/session/exit.rs:67-113` | read |
| No existing test pins the `input_closed` outcome, the `error` field, the group `SIGKILL` of a `SIGHUP`-ignoring generic child, or `kill` on an already exited session; `tests/daemon_cli/kill_and_down.rs` covers the claude, agy, generic, `--now` and not-ready paths through the daemon. | grep of `tests/`, `src/` | probed |
| `tracing` implements `Value` for `Option<T: Value>` and `field::display` wraps a `Display` value, so one `info!` call with `code = code` and `error = error.map(tracing::field::display)` omits an absent field and prints a present one exactly as the four-way match does. | tracing 0.1 docs | recall, to be probed by the pin (the log line text is the contract) |

The architect re-reads each row against the tree at lock time.

## 3. Target shape

Proposal (the consultant attacks it before the lock):

1. One group-signal helper. `fn signal_group(pid: Pid, signal: Signal) -> rustix::io::Result<()>` in `spawn.rs` (`pub(super)`): `kill_process_group`, with `ESRCH` mapped to `Ok(())`, any other error returned as it is. It replaces the 3j15 three-argument version (extending the signature rather than adding a second helper). Callers: `monitor_loop` (`if let Err(error) = signal_group(pid, Signal::KILL) { tracing::warn!(%error, "PTY teardown signal failed") }`, same text), `Session::drop` (the same, with "PTY drop signal failed", inside `if !self.child_done.load(Acquire)`), and `kill` (`signal_group(self.pid, Signal::HUP)?;` and `signal_group(self.pid, Signal::KILL)?;` with the `?` converting the errno exactly as `error.into()` does today).
2. `log_graceful` becomes one `tracing::info!` call with `session`, `outcome`, `code` (an `Option<&str>`) and `error` (an `Option<&anyhow::Error>` shown with `Display` through `field::display`); the log text of every present field is unchanged. If the probe shows the line text differs (field order, quoting) the developer reports it and the architect decides; the pins fix the text.
3. `graceful_exit`'s key press gets a name: `async fn press_exit_key(&self) -> ControlFlow<bool>` (`Continue(())` when the key was queued; `Break(true)` after logging `exited` when the session was already gone; `Break(false)` after logging `skipped`/`input_closed` with the error). The two call sites become `if let ControlFlow::Break(done) = self.press_exit_key().await { return done; }`. The key bytes live in the helper.
4. `kill` keeps its order exactly (claims row 1); the grace timeout and the second wait stay in `kill`. If after items 1 to 3 `cs check` still flags `kill` (Complex Method), the developer reports the number and proposes a cut (the candidate: the HUP, wait three seconds, KILL escalation as `async fn terminate_group(&self) -> anyhow::Result<()>`), the architect decides before it is written.

No new type, no trait, no parameter object. `ControlFlow` is `std::ops::ControlFlow`.

## 4. Pins (written first, shown passing on the unchanged code, in `src/session/exit/tests.rs`)

The child is `sh -c` writing markers into a temp directory; every wait is bounded; each pin compares exact values.

1. `kill` after exit: a child that has exited (`exit_code()` is `Some`); `kill(true)` and `kill(false)` return `Ok` within 100 ms (no wait, no escalation).
2. `kill(false)` on a generic child with the default `HUP` disposition returns `Ok`, the child is gone, within 2 s.
3. `kill(false)` on a generic child that ignores `HUP` (`trap '' HUP; echo $$ > pid; exec sleep 60`): every poll of `kill(pid,0)` that started before 2.9 s after the call began sees it alive, one poll started after 2.0 s, and the call returns `Ok` with the child gone by 8 s (the 3 s grace before the group `KILL`, as an inequality).
4. Log text, with a subscriber capturing into a buffer around the call: `graceful_exit` on a claude-harness child that is not ready logs the line containing `outcome="skipped" code="not_ready"` and no `error` field; on a `Generic` harness no `graceful exit` line is written. The `exited` and `timeout` outcomes stay with the daemon tests (they need a harness screen and the 10 s wait); the developer tries a unit pin for `exited` and `input_closed` through `log_graceful` or through a closed input queue and reports which have no seam.
5. `Session::drop` on a child ignoring `HUP` is covered by 3j15 pin 5, which must keep passing (the drop path now calls the new helper).

The architect checks each expected literal by hand from the unchanged code before the first run is shown.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j16-tester/` with `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Mutants: `ESRCH` mapping removed in `signal_group` (every caller must then surface an error for an already gone group: killed only if a pin sends a signal to a gone group, state the one that does or the survivor class); `ESRCH` mapped for every errno; `HUP` and `KILL` swapped in `kill`; the grace timeout 3 s to 1 s and 10 s; the second wait dropped; `child_done` guard dropped before the `KILL` (equivalent or not: classify); `?` replaced by logging in `kill`; `log_graceful` field dropped (`session`, `outcome`, `code`, `error` each); `error` printed with `Debug`; `press_exit_key` returning `Break(true)` for `Err`; the 300 ms gap dropped; the second key dropped; the `Drop` warn text changed (unobservable without capture, classify); the monitor's warn text changed. What the spec does not say: a `kill` on a session whose `child_done` is set but `exit_code` is not yet; a `graceful_exit` while `resetting` is true (`begin_reset` busy).

## 6. Order of work and acceptance

1. Pins first, run on the unchanged tree and shown passing; then the refactor.
2. `cargo test --lib session::exit`, `cargo test --lib session::spawn`, `cargo test --test daemon_cli` (the kill tests), then the whole `cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite at the same time).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/session/exit.rs src/session/exit/tests.rs src/session/spawn.rs src/session.rs`: `exit.rs` loses its three findings or the report says which remain; `session.rs:658` finding gone; the two other `session.rs` findings (`restore_draft`, `begin_delivery`) stay for 3j17.
4. `git status --short` shows only the assigned files; scratch under `target/scratch/3j16*` deleted.

## 7. Out of scope

`restore_draft`, `begin_delivery`, `reset.rs`, any change of kill order, timeouts, signals, key bytes or log wording, `Session::spawn`'s remaining Large Method.
