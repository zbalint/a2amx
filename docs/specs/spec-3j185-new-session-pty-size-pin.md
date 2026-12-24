# Spec 3j185: a new session's terminal has the requested size

## 0. Status

LOCKED.

Scope: `tests/daemon/session_creation.rs`, one added test. No production code, no change to another test or helper.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context `a2amx-pty-size-pin-3j185-2026-12-24`.
Test seam: the `NewSession` request through `Client`, observed by the child process itself.

## 1. Why

Opening the PTY at a fixed 80x24 while the session records the requested size passes the whole suite (75 suites,
2374 tests; run by the architect on 2026-12-24). No existing assertion tells a requested non-default initial size from 80x24 before an attach: the attach tests
check sizes around an attach (one checks `24 80`, which the fault satisfies), and the session summary reports the
recorded size.

## 2. `tests/daemon/session_creation.rs`

Add `#[tokio::test] async fn a_new_session_opens_its_terminal_at_the_requested_size()`:

- start a daemon with `common::start_daemon()` and connect a `Client`;
- create a session with `create_session` and `NewSession` overrides of `generic_session` (`create` fixes 40x5): `cols: 101`, `rows: 37`, argv
  `sh -c 'stty size > "$OUT.part" && mv "$OUT.part" "$OUT"; exec sleep 30'`, and `OUT` in `env` naming a file in the
  test's temporary directory (the rename keeps the test from reading a partly written file);
- take the first readable content of the file with `common::eventually`;
- shut the daemon down, then assert the content equals the literal `"37 101\n"` (so a failing run leaves no daemon).

No attach: an attach resizes the terminal and would hide the fault.

## 3. Out of scope

`src/`, resize behaviour, other sizes (zero is already refused and tested), the session summary.

## 4. Acceptance

1. `cargo test --test daemon`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. The new test passes on the current code (a contract test, no red phase).
3. Each mutant of `src/session/spawn.rs`, in a scratch copy, fails the new test: the PTY opened with
   `crate::emulator::Size { cols: 80, rows: 24 }` in place of `spec.size` in the `open_pty` call; the same call given
   `cols: spec.size.rows, rows: spec.size.cols`.
4. The test passes 20 repeated runs.
5. CodeScene reports no added finding (architect check).

The architect removes the `open_pty` size row from `docs/verification-debt.md` at acceptance.

## 5. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the PTY is opened with the request's size | `src/session/spawn.rs:288` (`tty::new(.., window_size(size), ..)`) and the `open_pty` call | read |
| the 80x24 mutant survives the whole suite | full `cargo test --no-fail-fast` on a scratch copy | probed |
| `env` reaches the child | `tests/daemon/attach_streams.rs:225-233` | read |
| `generic_session` is visible to `session_creation.rs` as a child module of `tests/daemon/main.rs` | `tests/daemon/main.rs:25` | read |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | §1 claimed no test reads the size before an attach resizes it; one attach test reads it once at start and accepts the fault | §1 reworded before lock |
| tester pass | tester (deepseek) | a size override inside the confined spawn wrapper survives | gap accepted, `docs/verification-debt.md` |
| tester pass | tester (deepseek) | a timeout while waiting for the file panics before the daemon shutdown | accepted: the daemon's drop cleans up on unwind |

Checks: developer 2 mutants and 20 runs; tester 3 mutants, 20 sequential and 30 loaded runs; architect 2 mutants in the launch path (both caught). Fresh `cargo fmt --check` and clippy clean, `cargo test` with `A2AMX_REQUIRE_NODE=1` 2375 passed, 0 failed, 3 ignored. CodeScene 203 to 203. Change tag: `engineering`.
