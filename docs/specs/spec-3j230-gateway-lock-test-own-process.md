# Spec 3j230: the gateway lock test runs in a process that spawns nothing

## 0. Status

LOCKED.

**Scope.** Developer: `tests/gateway_background/gateway_proc.rs` (remove one test and any import
that becomes unused) and a new file `tests/gateway_lock.rs` (that test). Architect at acceptance:
this spec's review record and `docs/backlog.md`. Does not touch: `src/`, `Cargo.toml`, any other
test. Location: main checkout, branch `develop`. Test seam: the public `a2amx::gateway_proc`.
Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

`lock_is_exclusive_and_state_reports_holder` failed twice in coverage-instrumented full runs, on
reacquiring the lock right after dropping it. The likely cause (not observed directly): the lock is
an `flock` on the open file and `GatewayLock` releases it only by closing its descriptor. Other
tests in the same process spawn children; between `fork` and `exec` a child holds a copy of every
descriptor, close-on-exec ones included, so the lock stays held after the parent drops it. Section 4
reproduces this on demand.

Rejected:

- A retry or a sleep before reacquiring: it hides the window and would also hide a real failure to
  release.
- An explicit unlock in `GatewayLock`'s drop: it changes production lock semantics, and
  `gateway up` passes the descriptor to the confined child on purpose.

## 2. Change

Move `lock_is_exclusive_and_state_reports_holder`, body byte for byte, into
`tests/gateway_lock.rs`, a standalone integration target with that one test. Give it the
`use` lines it needs and the crate attribute the other targets use
(`#![allow(clippy::expect_used, clippy::unwrap_used)]`) and a module comment of one or two lines
saying why it is alone. Nothing else goes in that file: its guarantee is that no other test shares
its process. In `gateway_proc.rs`, `State` and `LockError` leave the `use` line (no other test
there names them); `gateway_proc` and `tempdir` stay.

## 3. Out of scope

- The other tests of `tests/gateway_background/`, including those that hold a gateway lock while
  spawning: they do not take a lock again after dropping it, except one line in `launch.rs`
  (`pair_handover_decline_releases_lock_without_starting_gateway`), which takes and drops a lock
  just before starting a second `gateway up`. Its window is the lifetime of a temporary and it has
  not been seen to fail; it stays and is noted in the review record.
- `src/gateway_proc.rs`.

## 4. Acceptance

1. `cargo test --test gateway_lock` passes, 1 test; `cargo test --test gateway_background` passes
   with one test fewer than before; `cargo test`, clippy with `--all-targets -- -D warnings` and
   `cargo fmt --check` pass.
2. Root-cause probe, in a scratch snapshot under `target/scratch/` only, never committed. After
   `first` is acquired, a helper thread spawns a child (`spawn` does not return until `exec`) whose
   `pre_exec` writes one byte to a "ready" pipe and then reads one byte from a separate "release"
   pipe, using only async-signal-safe `read`/`write` (`libc`). The test waits for the ready byte
   with a bound, drops `first`, captures the result of `acquire` while the child is still blocked,
   writes the release byte unconditionally, joins the helper and reaps the child, and only then
   asserts that the captured result was `Err(LockError::Held)` and that a fresh `acquire` succeeds.
   The final `assert!(..is_ok())` of the moved test is replaced for the probe only. This shows the
   mechanism is sufficient; the historical failures were not observed directly. The probe's
   `unsafe` stays in scratch.
3. Mutant, scratch snapshot, under `timeout` and the AGENTS.md process guard, isolated: in
   `src/gateway_proc.rs`, on a successful `flock` and before the file is moved into the lock,
   `std::mem::forget(file.try_clone().map_err(|e| LockError::Other(e.into()))?)`.
   `cargo test --test gateway_lock` fails on the last assertion (the `Running` and `Held`
   assertions still pass).

## 5. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `acquire` takes a non-blocking exclusive `flock`; `GatewayLock` owns the `File` and has no `Drop` | `src/gateway_proc.rs:36-75` | read |
| Tests in the same target spawn processes (`sleep`, `sh`, the `a2amx` binary) | `tests/gateway_background/` | read |
| Integration targets under `tests/` are found without a `Cargo.toml` entry | no `gateway_background` entry in `Cargo.toml` | read |
| A forked child keeps an `flock` alive until `exec` closes the descriptor | Linux `flock` semantics | recall until probe 2 |
| `acquire` opens its descriptors close-on-exec and nothing in it spawns | `src/gateway_proc.rs:35-76` | read |

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium)
(one model for planning, working and advice). Tester: OMP, opencode-go/deepseek-v4.1-flash, with the
harness advisor. BLOCKED/amend cycles: 0.

| Stage | Found by | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft's claims, probe and mutant needed tightening before lock | folded before lock |
| implementation, tester pass | | no problems found; the fork-before-exec hold was reproduced by developer and tester | accepted (`engineering`) |

Noted, not changed: `pair_handover_decline_releases_lock_without_starting_gateway` takes and drops
a gateway lock just before spawning a second `gateway up`; its window is a temporary's lifetime and
it has not been seen to fail.
