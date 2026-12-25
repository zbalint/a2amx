# Spec 3j196: one command-polling loop in the daemon CLI tests, and a plain PTY drop

## 0. Status

LOCKED.

Scope: `tests/daemon_cli/main.rs`, `tests/daemon_cli/screen.rs`,
`tests/daemon_cli/activity_notices.rs`, `tests/common/pty.rs`. Tests only; no `src/` change.
Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Three helpers in `tests/daemon_cli` run an `a2amx` command until its output satisfies a condition or
a deadline passes, each with its own loop: `poll_until` and `screen_contains_until` in `main.rs`
and `assert_screen` in `screen.rs`. Two sleep 20 ms and stop when the command fails; `poll_until`
sleeps 100 ms and retries a failure. `PtyHarness::drop` unwraps an `Arc` and a `Mutex` to drop what
dropping the `Arc` drops anyway. Ledger E58, E59 and E60.

Rejected: making `poll_until` stop on every failed command (the activity tests retry one today);
an interval argument (no caller needs 20 ms: it only shortens a wait and spawns up to five times as
many processes); a helper in `tests/common` (no other binary needs it).

Other hand-written polls in `tests/daemon_cli` (`screen.rs` further down,
`activity_start_reset.rs`) are not part of this spec.

## 2. `tests/daemon_cli`

`poll_until(home, args, timeout, done: impl Fn(&Output) -> bool) -> Output` is the one loop for
these three helpers. It runs the command, returns when `done` or the deadline, and sleeps 100 ms
between runs. It does not look at the exit status itself.

- `screen_contains_until` keeps its name and signature: 10 s, done when the command failed or
  stdout contains `expected`.
- `assert_screen` keeps its name, `#[track_caller]` and both final assertions: its `output` comes
  from `poll_until`, 10 s, done when the command failed or stdout equals `expected`.
- The three callers in `activity_notices.rs` adapt their closures to take `&Output` and read its
  stdout. They do not look at the status, as today. Where a closure borrows from the text, bind
  `let text = stdout(output);` first: `activity_notices` returns slices of it.

The one behaviour change: the two screen helpers wait 100 ms, not 20 ms, between runs.

## 3. `tests/common/pty.rs`

In `Drop for PtyHarness`, replace the `if let ... try_unwrap ... into_inner` block with
`drop(self.pty.take());`, between the writer drop and the reader join, with the comment
"Release the PTY before joining so a live child cannot keep the reader blocked."

## 4. Out of scope

Other polling loops, `common::eventually`, other `tests/common` code, the harness's `Arc`/`Mutex`
types, the ledger, `docs/verification-debt.md` (the architect updates its `poll_until` row),
changelog.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `rg -c "Instant::now\(\) >= deadline" tests/daemon_cli/main.rs tests/daemon_cli/screen.rs`
  prints only `tests/daemon_cli/main.rs:1`.
- CodeScene: `scripts/codescene-count.sh scan --out BASE LOCK_SHA`, then
  `scan --out CAND --index` (after the architect stages), then `compare BASE CAND`: the findings for
  E58, E59 and E60 are gone and no row is added.
- Mutants, each alone, in a scratch copy, bounded as `AGENTS.md` says, all isolated. Build the test
  binary first so no time limit includes compiling.
  - `poll_until` returns after the first run (not: `done` false):
    `cargo test --test daemon_cli activity_notices::activity_notices_report_peer_transitions_once_in_order -- --exact`
    fails.
  - `drop(self.pty.take());` removed: run
    `cargo test --test daemon_cli screen::screen_does_not_resize_or_detach_an_attached_session -- --exact`
    under `timeout 15`, below the fixture child's 30 s sleep, after checking it passes unmutated
    within that limit. It times out in teardown. Stop the test daemon it leaves.
  - Expected to survive, record each: ignoring the deadline, dropping the failed-command term in
    either screen predicate, and `contains` for equality in `assert_screen`. Classify them as
    `AGENTS.md` says.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| `poll_until` has three callers, all in `activity_notices.rs`, all asserting success afterwards | `activity_notices.rs:122,174,222` | read (consultant) and `rg` |
| no `PtyHarness` field gives the `Arc` a second owner, so dropping it drops the PTY | `tests/common/pty.rs:114-130,338-366` | read (consultant) |
| the reader owns a cloned master and treats a zero read or `EIO` as end of file; a descendant holding the slave can delay that | `tests/common/pty.rs:371-386` | read |
| the stop and deadline survivors are already recorded | `docs/verification-debt.md:75` | read |
| the two mutants are caught by the named tests | predicted | not run |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0. Both simplifications are tagged
`engineering` by the consultant. Final run by the architect: 2387 passed, 0 failed, 3 ignored;
CodeScene 179 to 176, nothing added.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft made `poll_until` stop on every failed command, which the activity tests retry | the caller's predicate decides; one 100 ms interval |
| draft review | consultant | mutant recipes would have looked green: no compile excluded, no bound under the fixture child's sleep; "one loop" overstated | recipes rewritten, scope of the claim narrowed |
| draft review, second | consultant | the end-of-file claim for the PTY reader was too strong; a borrow trap in an activity closure | wording and instruction added before lock |
| implementation | architect | the developer went idle twice without a report and its mutant runs were cancelled by the prompts | mutants handed to the tester |
| tester pass | tester | §5 expected the no-deadline mutant to survive; it hangs `team_up_forwards_watch_entries`, which never sees the notice it waits for | pre-existing weak test, in `docs/verification-debt.md`; next spec |
| tester pass | tester | the developer's scratch builds shared `target/`; the tester's shell still pointed at an older spec's target directory | package cleaned in both before the checkout runs |

Survivors: ignoring the deadline is caught only by that hang; dropping either failed-command term,
`contains` in `assert_screen` and (architect) returning on the first output in `assert_screen`
survive, one row in `docs/verification-debt.md`. Returning on the first output in
`screen_contains_until` is caught by the heartbeat tests.
