# Spec 3j61: kill and down test fixtures, one daemon fixture and named log assertions

## 0. Status

LOCKED. Context id `a2amx-kill-down-3j61-2026-12-12`. Base: `develop` at the commit that holds this spec (39531ec or later). Branch:
`develop` (no new branch). Scope (edit): `tests/daemon_cli/kill_and_down.rs` only, and a `docs/verification-debt.md` row if the
tester classes a survivor no seam. Does not touch `src/`, `tests/daemon_cli/main.rs` (`Cleanup`, `run`, `stdout`, `stderr` stay as
they are), the other `tests/daemon_cli/*.rs` files, `tests/common`, `AGENTS.md`, `Cargo.toml`. Test-only: no test is added, removed,
renamed or loosened and no assertion changes meaning. Not a public-interface change. Third spec chosen by the owner's rule "group
findings by file or type, several per spec": one file, 19 findings, one design (the fixtures of one test file).

## 1. Why

`target/scratch/base-3j61/findings.tsv` lists in `tests/daemon_cli/kill_and_down.rs` 13 Code Duplication, 5 Large Assertion Blocks and
1 Large Method (`ExitFixture::start`, 107 lines). Reading the file, three roots:

- Four tests (lines 4, 29, 52, 88) open with the same seven lines (`kill_and_down.rs:5-11`): a temp dir, the `state` path, a `Cleanup` guard, `daemon start`,
  `new --detach -- sh -c <command>`, the success check and the trimmed id. Only the shell command differs (`sleep 30`, `exit 7`).
- Eleven tests assert the daemon log with the same four-line block, `assert!(fixture.log().contains(..), "{}", fixture.log())` or its
  negation (the not-ready test spells it over more lines); the message repeats the log only to show it on failure.
- `ExitFixture::start` writes a 25-line Python script, builds a fake `agy` shell script with the plugin state, starts the daemon with
  an optional `PATH` and creates the worker: four steps in one 107-line function, with the Python text and the shell text inline.

`StartedDaemon::start` does not reuse `start_daemon_with_info_log` (`main.rs:55-60`): the four tests do not set `RUST_LOG` and `ExitFixture` also needs `PATH`; `main.rs` is out of scope. `StartedDaemon` and `ExitFixture` both carry `_dir`, `home` and a stopping `Drop`; the overlap (three lines each) is accepted.

Alternatives rejected: a shared fixture in `main.rs` for all of `tests/daemon_cli` (ten files, 60-odd preambles; a later spec when
the other files are grouped, and not needed for this one); folding `ExitFixture` into the new daemon fixture (the exit tests need
the script, the record file and the log, the four tests need none of them); a helper for `let killed = run(..); assert!(killed.status
.success(), ..)` (seven sites, a one-line pass-through).

## 2. Target shape

All private to `tests/daemon_cli/kill_and_down.rs`:

1. `struct StartedDaemon { _dir: tempfile::TempDir, home: PathBuf }` with `fn start() -> Self` (temp dir, `state` home, then `Self` is built, then `daemon
   start` runs and its success is asserted with `stderr` as the message: the guard exists before the side effect, so a failing assertion
   still stops a daemon that did start; `Drop` runs `daemon stop --yes`, as `Cleanup` does, and `Drop::drop` runs before the `TempDir`
   field drops) and `fn detach(&self, command: &str) -> String` (runs
   `new --detach -- sh -c <command>`, asserts success with `stderr` as the message, returns the trimmed id). The four preamble tests
   use it. The `Cleanup` guard in `main.rs` stays for the other files.
2. On `ExitFixture`: `#[track_caller] fn assert_logged(&self, needle: &str)` and `#[track_caller] fn assert_not_logged(&self, needle: &str)`,
   each reading `daemon.log` once and asserting with `daemon.log lacks {needle}:\n{log}` (resp. `contains`) as the message, so the
   panic points at the test line and the log shown is the log checked (today it is read twice). The needles stay the exact strings the tests use today (`outcome="exited"`, `outcome="timeout"`,
   `outcome="skipped" code="not_ready"`, `graceful exit`).
3. `ExitFixture::start` loses its inline text and the agy branch: the Python script becomes `const EXIT_SCRIPT: &str`; the fake
   `agy` setup (the two files, the permissions, the `PATH` string) becomes `fn install_fake_agy(&self) -> String` returning the
   `PATH` value (`let path = (harness == "agy").then(|| fixture.install_fake_agy());`; the two `if let Some(path)` envs of `start` stay,
   because making `PATH` unconditional would install a fake `agy` for the claude and generic tests; it also writes the installed-copy stub
   `home/bin/a2amx` the agy harness checks, which a one-line comment states); `start` keeps the daemon start, the worker creation and the `fixture-ready` wait. This is a split along
   responsibility (the fake `agy` is its own filesystem fixture used only for the `agy` harness), not a line-count split; the
   consultant is asked to attack it.

## 3. Claims

| claim | where | how |
| --- | --- | --- |
| tests at lines 4, 29, 52, 88 share the seven-line preamble (`sleep 30` three times, `exit 7` at :93) | `kill_and_down.rs:5-11,93` | read (consultant) |
| `Cleanup` takes `&Path`, runs `daemon stop --yes` on drop | `tests/daemon_cli/main.rs:78-85` | read |
| `ExitFixture::start` is used by 11 tests, nowhere else | `rg -n ExitFixture tests` | probed |
| the log assertion block appears in 11 tests (`grep -c` finds 11 lines `fixture.log()` alone and 10 `fixture.log().contains`; the not-ready test splits the call over lines); exactly four are negated (:255, :336, :362, :388) | `grep -c`, read | probed |
| the fake `agy` records installs in `agy-installed` and the agy test does not assert it (verification-debt M9b) | `kill_and_down.rs:150-170`, `docs/verification-debt.md:11` | read |
| findings in the file: 13 dup, 5 large assertion, 1 large method | `base-3j61/findings.tsv` | probed |
| the kill, `--now`, timeout and not-ready behaviors live in `src/session/exit.rs` and the confirmation text in `src/commands` | `rg` over `src` | probed (consultant to confirm exact files) |

## 4. Pins and mutation

No new tests. The existing suite is the contract. The tester runs the same bounded mutants before and after (isolated; none touches
`foreground` or `current_exe`; all start real daemons, so the `pgrep -c -x a2amx` guard applies) and compares kill sets; a kill by the
outer timeout counts as killed. Sites (read by the consultant): `src/session/exit.rs` lines 11 (`GRACEFUL_TIMEOUT` 10 s), 12
(`EXIT_KEY_GAP` 300 ms), 27 (`graceful &&`), 30 (HUP), 31 (the 3 s HUP-to-KILL timeout; not the tests' own `< 3 s` bound at :268/:287),
70 (generic early return), 73-79 (`begin_reset` skip), 82-85 (the not-ready gate; mutate here, not `reset_gate_reason` in
`src/session/reset.rs`, which `reset` tests share), 89 (the `Claude | Agy` second key), 100 (exited/timeout label); the `--now` wiring at
`src/daemon/launch.rs:500`, `src/daemon/lifecycle.rs:215`, `src/daemon/serve.rs:76`, `src/commands/sessions.rs:186`,
`src/commands/team.rs:791`, `src/commands/daemon.rs:226`; the kill confirmation in `src/commands/sessions.rs` at 174 (`running`), 175
(`running && !options.yes`), 176 (prompt), 179 (refusal text), 183 (the `not killed` return). A mutant killed before and not after is a defect of the
refactor. Timing-sensitive mutants (exit.rs 11, 12, 31) and their pins are rerun at least 3 times. The agy test needs `python3`; if it
is missing every exit test fails before and after alike, which the tester notes. Mutation only in a scratch snapshot, bounded as
`AGENTS.md` says.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only `tests/daemon_cli/kill_and_down.rs`, this spec and, if needed, `docs/verification-debt.md`.
3. `cargo test --test daemon_cli -- --list` names the same tests before and after; each test keeps its `assert*` calls except where an
   assert moves into `assert_logged`, `assert_not_logged` or `StartedDaemon::start` (the developer lists each; `start` adds a failure message
   to today's bare `assert!(run(daemon start).status.success())`).
4. CodeScene compare against `target/scratch/base-3j61`: the findings of the file never rise, none is added anywhere, total at most
   the base. Hand estimate (not a scan): the Large Method goes, 3-6 of the 13 duplication findings go; the Large Assertion Blocks and the near-twin tests
   stay and are named in the review record. If a rise appears that no clean revision clears, the architect stops and reports it to
   the owner before commit; the criterion is not relaxed. Scan form:
   `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out DIR --index` after `git add` of the changed file, then
   `compare target/scratch/base-3j61 DIR`; the developer runs `git restore --staged .` afterwards and the architect repeats the scan.
5. Mutation pass as in section 4.
6. The a2amx binary of a working session is not rebuilt from this tree.

## 6. Out of scope

`src/`, `main.rs`, every other `tests/daemon_cli/*.rs`, `tests/common`, renaming or reordering tests, any timing value, the
agy-install assertion named in `docs/verification-debt.md` (M9b stays a ledger gap), a fixture shared across the daemon_cli files.
