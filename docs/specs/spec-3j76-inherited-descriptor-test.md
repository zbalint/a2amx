# Spec 3j76: a descriptor the daemon inherited is not passed to its sessions (hardening test for the 3j75 survivor)

## 0. Status

LOCKED. Context id `a2amx-inherited-descriptor-test-3j76-2026-12-15`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `40a3799`. Test-only (no `src/` change).

Scope (may be edited): `tests/daemon/session_creation.rs` (one new test).
Does not touch (the architect edits `docs/verification-debt.md:90` to name the new test in the accepting commit): `src/`, `tests/common/`, `tests/confine/` (the confined descriptor test stays as it is), `docs/verification-debt.md` (the architect edits it in the accepting commit).

## 1. Why

`mark_inherited_fds_cloexec` (`src/session/spawn.rs:199`, called first thing in `Daemon::start`, `src/daemon/lifecycle.rs:89`) sets close-on-exec on every descriptor from 3 up, so a descriptor the daemon process inherited from its launcher never reaches the sessions it spawns (and, for a confined session, never reaches the sandbox). The spec 3j75 tester replaced the function with `Ok(())` and every test stayed green: the descriptor test in `tests/confine/real_bwrap/session.rs` only sees 0 to 3, because nothing in a test process holds a descriptor without close-on-exec when the daemon starts. This is a security path (a leaked descriptor), and `docs/verification-debt.md` lists it as a gap that needs the owner's approval to stay open. This spec closes it.

Read: `Daemon::start` runs in the test process for `common::start_daemon` (in-process), so a descriptor the test opens before the start, with close-on-exec cleared, is exactly what the function must handle. Probed on the real binary at `40a3799` (scratch daemon started by `sh -c 'exec 9</dev/null; exec a2amx ... daemon start --foreground'`, then `a2amx new` listing `/proc/self/fd`): the session sees `0 1 2 3` only (3 is the listing command's own directory descriptor), fd 9 is absent.

Alternatives rejected: a second descriptor test in `tests/confine/` (the behavior is the daemon's, not the sandbox's; it needs no `bwrap`); a subprocess daemon with a shell `exec 9<` wrapper (the in-process start is the same code path and needs no new harness); a unit test of the private function (the AGENTS.md rule: public seams only).

## 2. Target shape

One test in `tests/daemon/session_creation.rs`, `a_descriptor_without_close_on_exec_is_not_passed_to_a_session`, beside `cwd_environment_and_argument_boundaries_reach_the_child` (line 702):
1. Open a descriptor at a fixed high number and clear its close-on-exec flag with safe APIs only: `let file = std::fs::File::open("/dev/null").unwrap();` then `let leaked = rustix::io::fcntl_dupfd_cloexec(&file, 200).unwrap();` (an `OwnedFd` numbered 200 or above) then `rustix::io::fcntl_setfd(&leaked, rustix::io::FdFlags::empty()).unwrap();` (`rustix` is a normal dependency, `Cargo.toml:16`; both functions are in `rustix::io`, ungated by features). No `unsafe`. The fixed floor keeps the number clear of the descriptors the session's own shell and `ls` open (the lowest free number, 3, and dash's saved descriptors from 10 up), which a free-numbered descriptor could collide with and fail the real code falsely.
2. Start the daemon after that (`common::start_daemon().await`), so `Daemon::start` marks the descriptor.
3. Create one `Request::NewSession` (`sh -c`, like the neighbor test) whose script is `ls /proc/self/fd > FILE` (the external command makes its own redirect in the child; do not redirect a builtin loop, dash saves its stdout in a descriptor from 10 up) with FILE in the daemon's temp directory, then waits for the file as the neighbor test waits for its output.
4. Parse the file into a `Vec<i32>` (whole numbers, never a substring test). Assert it contains 0, 1 and 2 (the listing ran), and does not contain `leaked.as_raw_fd()` (needs `use std::os::fd::AsRawFd`). Message: `leaked descriptor {fd} reached the session: {listed:?}`.
5. Keep `leaked` alive until after the assertion (`drop` at the end), shut the daemon down.
A parallel test of the same binary that spawns a child while `leaked` is open without close-on-exec lets it inherit one extra descriptor: nothing in `tests/daemon/` asserts on descriptors, so this is harmless; the window ends at the `Daemon::start` marking (the function marks the whole process).

## 3. Out of scope

`src/`; the confined descriptor test; moving `mark_inherited_fds_cloexec`; adding a descriptor test for the confined path; any other survivor of the 3j75 review record.

## 4. Acceptance

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`: no output.
2. `cargo test --test daemon a_descriptor_without_close_on_exec` passes on the base (a contract test: it passes on the current code, so there is no red phase), and the full `cargo test` passes (all suites, no failures; the count is whatever the run reports, one more than at `40a3799`).
3. The mutant (isolated: it does not touch `current_exe`, `foreground` or any re-executing path): mutate `src/session/spawn.rs` in the checkout and restore it by checksum (AGENTS.md prefers this to a second copy), replacing the body of `mark_inherited_fds_cloexec` with `Ok(())`, and run only `cargo test --test daemon a_descriptor_without_close_on_exec`, under `timeout 300`, with `ulimit -u` left as inherited and `pgrep -c -x a2amx` checked before and after (stop if it grew by 40); the new test fails with the leaked-descriptor message (killed). If it does not fail, stop and report `BLOCKED — SPEC ADJUDICATION REQUIRED` with the descriptor list (the claim that a spawned session inherits a non-close-on-exec descriptor is the spec's own).
4. `git status --short` lists only `tests/daemon/session_creation.rs`, `wc -l` under 1,000 (757 now).
5. The architect's CodeScene scan shows no new finding.

## 5. Mutation check

The 3j75 survivor above (item 3), plus: the CLOEXEC loop fallback (`/proc/self/fd`) is reached only when `close_range` returns `ENOSYS`; it has no seam on this kernel (record it). A mutant that marks only from descriptor 4 up (`3` to `4`): the test's descriptor is 200 or above, so it survives; `no seam` (a descriptor at exactly 3 is not stable in a test process). A mutant that starts the range above 200 (`3` to `201`) is killed. Each mutant is isolated; each runs only the one new test as in §4.3.

## 6. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `mark_inherited_fds_cloexec` is `pub(crate)` and called only from `Daemon::start` | `src/session/spawn.rs:199`, `src/daemon/lifecycle.rs:89`, `rg` over `src tests` | read, probed |
| `common::start_daemon` runs `Daemon::start` in the test process | `tests/common/mod.rs` | read (the neighbor tests call it) |
| a session of a real daemon with an inherited fd 9 lists only 0 to 3 | scratch daemon at `40a3799` | probed |
| `rustix` is a dependency; `fcntl_setfd` and `fcntl_dupfd_cloexec` are in `rustix::io`, ungated by features | `Cargo.toml:16`, `src/session/spawn.rs:233` (`fcntl_setfd` used) | read |
| a non-confined session's `pre_exec` closes only the PTY slave and master, so a non-close-on-exec descriptor reaches the shell | alacritty_terminal 0.26.0 `tty/unix.rs` `from_fd`, spawned at `src/daemon/launch.rs:470` | read |
| `mark_inherited_fds_cloexec` acts on the whole process, so no other test's `Daemon::start` can make this test vacuous | `src/session/spawn.rs:199-214` | read |
| the 3j75 tester's mutant survived the confined descriptor test | `docs/verification-debt.md:90` | read |

## 7. Order of operations

A test-only change: the test opens a file, starts a temp daemon, creates one session and shuts down; a failed run leaves the temp directory to the tempdir guard. The developer works in the checkout and leaves the change unstaged and uncommitted.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant Claude (a2amx-consultant, harness `claude`; its report does not state the model id); developer harness `agy`, planning and working Gemini 4 Hydrogen (Medium), no advisor; tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Process note: the tester's inherited `ulimit -u` is 306 and stays the bound (rulings of 3j74 and 3j75); the assignment's own wording contradicted itself ("do not touch ulimit" and the AGENTS.md subshell limit), the tester asked, and the architect ruled that no ulimit command runs. The tester's one attempt to set a limit failed with `Operation not permitted` and changed nothing.

Result: one test added, `tests/daemon/session_creation.rs` 757 to 818 lines. Architect fresh checks on the staged tree: fmt, clippy, `git diff --check`, full `cargo test` 2129 passed, 0 failed, 3 ignored; CodeScene scan against `base-3j75`: 616 to 616, nothing added. Mutants: the spec's `Ok(())` mutant killed by the developer, the tester and the architect (`leaked descriptor 200 reached the session: [0, 1, 2, 200, 3]`); range start `3` to `201` killed; `CLOSE_RANGE_CLOEXEC` and the result check mutants killed at daemon startup (not through the new assertion). Survivors: start `3` to `4` (no seam, fd 3 unstable; the fd is fixed at 200), the `/proc/self/fd` fallback (no seam, `ENOSYS` only), and a test that re-marks its own descriptor close-on-exec (vacuity of the setup, not a production mutant).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Claude) | a free-numbered leaked descriptor could collide with the shell's or `ls`'s own descriptors (3, or dash's saved descriptors from 10 up) and fail the real code falsely (architect miss: the draft used a free number) | the descriptor is dup'd to 200 or above |
| Draft review | consultant | a builtin loop redirected with `> file` makes dash save stdout in a descriptor from 10 up; the assertion could be a substring test | `ls /proc/self/fd > FILE` and a `Vec<i32>` assertion with 0, 1, 2 present |
| Draft review | consultant | mutation run lacked its bounds; wrong anchor `spawn.rs:231`; spec said "scratch copy" against AGENTS.md; claims table lacked the spawn path row | folded before the lock |
| Assignment | architect | the tester assignment said both "do not touch ulimit" and "lower ulimit in a subshell" (architect miss: a template line copied without reading it against the earlier ruling) | tester asked; ruled no ulimit command |
| Tester pass | tester | the first mutant probe tried a subshell ulimit and failed | abandoned per the ruling, not credited |

Change tags: the one test is `engineering` (it closes a security-path survivor; no helper added).
