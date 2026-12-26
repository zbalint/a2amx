# Spec 3j210: attach stream and session creation tests as modules by behaviour

## 0. Status

LOCKED.

Scope: `tests/daemon/attach_streams.rs` (replaced by
`tests/daemon/attach_streams/{mod,top_rows,takeover,backpressure,lifecycle_and_scroll}.rs`),
`tests/daemon/session_creation.rs` (replaced by
`tests/daemon/session_creation/{mod,validation,registry,launch}.rs`), and
`docs/verification-debt.md` (the file paths in rows 90, 139 and 147, and one new row). Main checkout, branch `develop`,
base `b001c9b`. Context: `a2amx-codescene-triage-2026-12-22`. Reference:
`target/scratch/3j210-trial/attach_streams.diff` and `session_creation.diff`.

## 1. Why

Ledger E163 and E164: `tests/daemon/attach_streams.rs` (728 lines) holds client-reserved top
rows, controller takeover, back-pressure, and detach, exit and scroll behaviour. Ledger E123:
`tests/daemon/session_creation.rs` (621 lines) holds request refusals, ids and names, and how the
child is launched.

Rejected: splitting `tests/team/parse_sessions.rs` (E120) the same way; it leaves two new Code
Duplication findings between two tests that pin different rules, so the row stays open.

## 2. `tests/daemon/attach_streams/`

`mod.rs` holds only `use super::*;` and the module declarations. `top_rows.rs` (3 tests),
`takeover.rs` (3), `backpressure.rs` (2), `lifecycle_and_scroll.rs` (6: a session kept
running across resize, detach and disconnect, final output, snapshots and scroll history, exit
delivery; the trial's `exit_and_scroll.rs`).

## 3. `tests/daemon/session_creation/`

`mod.rs` holds `assert_new_session_refused` (used by `validation.rs` and
`registry.rs`) and the module declarations. `validation.rs` (7 tests with their helpers and
`NEEDS_COMMAND_AND_SIZE`, including `a_refused_new_session_does_not_consume_a_session_number`),
`registry.rs` (4: names and ids in the session registry, including
`failed_spawns_and_zero_sizes_leave_no_sessions`; the trial's `ids_and_names.rs`), `launch.rs` (5).

`tests/daemon/main.rs` is not edited: `mod attach_streams;` and `mod session_creation;` resolve
to the directories.

## 4. Bodies unchanged

Every test and helper keeps its name and body; only module paths, `use` lines and visibility
needed across the new modules change.

## 5. `docs/verification-debt.md`

- A row or cell that names a test by the old file path gets the new path of that test. Row 90's test is in
  `launch.rs`, row 139's in `validation.rs`, row 147's in `lifecycle_and_scroll.rs`. A mention
  of the module name `session_creation` alone stays.
- One new row, for spec 3j209: in `tests/explain/control.rs`, `wait_explain` may ignore its
  predicate and still pass (it failed one of five runs on timing). Class: no seam. The 3j209 record calls it unobservable; the architect
  reclassifies it, because the difference is observable but only by nondeterministic timing. It predates the
  merged helper (the two wait functions it replaced had the same property). Closed by a
  deterministic seam that holds the state being polled for until the test has seen an earlier
  report. Source: spec 3j209 tester (observation), architect (class).

## 6. Out of scope

`src/`, `tests/daemon/main.rs`, other tests, ledger, changelog, `docs/specs/` history. The raw
`Hello` setup repeated in the top-rows tests stays.

## 7. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test daemon -- --list` has the same tests; only module prefixes change.
- A function-body comparison shows no difference.
- CodeScene compare: E163, E164 and E123 are gone, nothing added.
- Mutants, isolated: none required beyond the body comparison, because no body changes and every
  test keeps running (`--list` parity).

## 8. Claims

| claim | where | verified |
| --- | --- | --- |
| outside specs, the CodeScene ledger and triage, and `docs/backlog.md:133` (file name only, history), the paths needing an update are rows of `docs/verification-debt.md` (lines 90 and 139 name `session_creation.rs`, line 147 `attach_streams.rs`) | python scan of that file; grep of docs, README, scripts, `.github` | read by architect |
| `tests/daemon/main.rs:146` and `:152` declare the two modules | grep | read by architect |
| trial: daemon 84 passed, clippy and fmt clean, 14 and 21 bodies unchanged, all new files without findings | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), no advisor stated; tester openai-codex/gpt-6.1-terra (OMP).
BLOCKED cycles: 0. Both splits are tagged `engineering` by the consultant. Final run by the
architect: 2388 passed, 0 failed, 3 ignored; fmt and clippy clean. CodeScene 133 to 130, no new
finding. The architect's mutant (a session request refusal message reworded in
`src/daemon/session_request.rs`) was killed by four moved tests.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | `ids_and_names` and `exit_and_scroll` did not describe all their tests | renamed `registry` and `lifecycle_and_scroll`, before lock |
| draft review | consultant | the new debt row's class contradicted the 3j209 record without saying so | section 5 states the reclassification, before lock |
| draft review | consultant | the claim about documents naming the old paths was too broad | narrowed, before lock |
| implementation | architect | the developer was reported idle during an 18 minute test run, before its report | asked once; the report followed |
| tester pass | tester | its report said the full run ran the daemon target twice | corrected by the tester |
